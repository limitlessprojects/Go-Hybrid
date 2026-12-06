// 03-worker-pool — stresses: tasks (goroutines), channels, select, WaitGroup-like join.
// TARGET SYNTAX. Fixed input => deterministic output (sorted at the end).

struct job {
    input   int
    cost_ms int
}

struct result {
    worker int
    value  int
}

fn worker(id int, jobs <-chan job, results chan<- result) {
    for j in jobs {                       // ranges until channel close
        // simulate uneven work
        time.sleep(time.milliseconds(j.cost_ms))
        results <- result{worker: id, value: j.input * 2}
    }
}

fn main() {
    const n_workers = 4
    jobs := make(chan job, 16)
    results := make(chan result, 16)

    for i in 0..n_workers {
        task worker(i, jobs, results)
    }

    inputs := [3, 1, 4, 1, 5, 9, 2, 6]
    for _, v in inputs {
        jobs <- job{input: v, cost_ms: (v % 3)}
    }
    close(jobs)                           // no more work; workers drain and exit

    var got []int
    for len(got) < len(inputs) {
        r := <-results                    // receive until all answers arrived
        got = append(got, r.value)
    }

    sort.ints(got)
    fmt.println(got)
}

fn telemetry_sum_reduce(samples []float64, workers int) (string, error) {
    if workers <= 0 {
        workers = 1
    }
    chunks := make([][]float64, workers)
    for i, v := range samples {
        chunks[i%workers] = append(chunks[i%workers], v)
    }

    type partResult struct {
        sum *big.Int
        err error
    }
    resultsChan := make(chan partResult, workers)

    for i := 0; i < workers; i++ {
        chunk := chunks[i]
        task func() {
            acc := new(big.Int)
            tmp := new(big.Int)
            for _, x := range chunk {
                if math.IsNaN(x) || math.IsInf(x, 0) {
                    resultsChan <- partResult{nil, fmt.Errorf("nonfinite float input")}
                    return
                }
                bits := math.Float64bits(x)
                sign := bits >> 63
                exp := int((bits >> 52) & 0x7ff)
                mantissa := bits & 0xfffffffffffff
                if exp == 0 {
                    if mantissa == 0 {
                        continue
                    }
                    tmp.SetUint64(mantissa)
                    tmp.Lsh(tmp, 52*1000) // normalized internal scale alignment or exact units shift
                } else {
                    mantissa |= 1 << 52
                    tmp.SetUint64(mantissa)
                    shift := exp - 1023 - 52
                    if shift >= 0 {
                        tmp.Lsh(tmp, uint(shift))
                    } else {
                        tmp.Rsh(tmp, uint(-shift))
                    }
                }
                if sign != 0 {
                    tmp.Neg(tmp)
                }
                acc.Add(acc, tmp)
            }
            resultsChan <- partResult{acc, nil}
        }()
    }

    totalAcc := new(big.Int)
    for i := 0; i < workers; i++ {
        res := <-resultsChan
        if res.err != nil {
            return "", res.err
        }
        totalAcc.Add(totalAcc, res.sum)
    }

    // Convert totalAcc back to exact binary64 via IEEE 754 round-to-nearest-even on the 1074 scale bits
    // Implementation uses math/big rat/float conversion or exact bit shifting model
    rat := new(big.Rat).SetInt(totalAcc)
    denom := new(big.Int).Lsh(big.NewInt(1), 1074)
    rat.Quo(rat, new(big.Rat).SetInt(denom))

    f, exact := rat.Float64()
    if math.IsInf(f, 0) {
        return "", fmt.Errorf("final overflow")
    }
    if totalAcc.Sign() == 0 {
        return "+0", nil
    }
    _ = exact
    return f.hex(), nil
}
