# Source-driven error diffusion

Experiment for [#5009](https://github.com/limitlessprojects/Go-Hybrid/issues/5009), based on upstream `4cae4a26`.

## Hypotheses recorded before execution

1. A recognizer for one serial row-major Go loop can recover the weighted scatter destinations and integer divisor, then generate a gather kernel. On opaque eight-bit grayscale input and a black-and-white palette, the palette indices must match both the serial source and the Go standard drawer, byte for byte.
2. A certificate derived from those source offsets can establish a legal tile order and bound scratch reuse. An independent checker must reject an unskewed Floyd–Steinberg schedule and a ring of only two 64-pixel tile columns.
3. Changing a supported weight, divisor or edge set must change the generated program and preserve the modified serial result. Moving the division, adding a side effect, or writing outside the recognized stencil must stop generation.

Use a deterministic input corpus spanning tile edges and repeated scratch reuse. Exercise parallel worker counts under the race detector. This experiment measures semantic agreement for an isolated Go source form. It makes no throughput claim.

Prepared with OpenAI Codex.

## Results on Go 1.26.9, darwin/arm64

The generator recovered the four weighted writes and the divisor from `serial.go`. It derived `u = x + y` and three columns of scratch. The original proposal used `x + 2*y`. A down-left step can leave `u` unchanged because the consumer is still on a later row inside the tile, or in a later tile band. The generated Go contains the reversed offsets and weights in its gather expression.

The checker replayed all 2,048 combinations of edge and tile residue for each candidate. Both skews passed with three columns. An unskewed schedule fails on the edge from (64, 0) to (63, 1). With skew one and a 128-slot ring, (56, 7) and (184, 7) map to the same slot. The consumer (57, 8) and the overwriter (184, 7) can both run in phase two. With a 192-slot ring, the overwriter of a given address is three phases later and all consumers are at most two phases later.

The emitted program agreed with the serial source and Go's standard drawer on all 1,458 six-pixel input images, plus 192 worker-count comparisons across 16 shapes and three input patterns. The shapes include empty images, tile boundaries and repeated ring wraps. Changing one weight, halving the divisor, and removing every southward edge each produced a compiled program whose output differed from the original and matched its own serial oracle at four worker counts. The east-only program inferred zero skew and two retained columns. Twelve source changes outside the supported grammar stopped generation. The race-enabled suite and `go vet` passed.

## Reproduce

```sh
cd spikes/w5009-dither-source
go generate ./...
go test -race -count=1 -v ./...
go vet ./...
```

`lower.go` accepts a single standalone file with the loop frame shown in `serial.go`, one to four distinct writes into its padded scratch array, positive integer weights up to 32, and a divisor from 1 through 256. Each clamped black-and-white residual has magnitude at most 32,767, so these weights keep the combined error within an int32. The caller supplies immutable, packed grayscale input and nonnegative dimensions for which the padded allocation fits. General palettes, source aliases, equivalent loop spellings and integration with Hybrid's compiler remain open. The next experiment is to recover the same recurrence from two alternating error rows without trusting an external annotation.
