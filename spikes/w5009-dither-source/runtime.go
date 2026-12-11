package main

import "sync"

//go:generate go run lower.go runtime.go -in serial.go -out parallel_gen.go

const tileWidth, tileHeight = 64, 8

type tile struct{ column, band int }

type scratch struct {
	values        []int32
	width, stride int
}

func (s *scratch) at(x, y int) int32 {
	if x < 0 || x >= s.width || y < 0 {
		return 0
	}
	return s.values[y*s.stride+x%s.stride]
}

// The caller supplies an immutable packed image of width*height bytes, with
// nonnegative dimensions small enough to allocate the serial padded image.
func drawTiles(src []byte, width, height, workers, skew, columns int, divisor int32, gather func(*scratch, int, int) int32) []byte {
	out := make([]byte, len(src))
	if width == 0 || height == 0 {
		return out
	}
	stride := min(width, columns*tileWidth)
	s := scratch{make([]int32, height*stride), width, stride}
	work := func(t tile) {
		for y := t.band * tileHeight; y < min((t.band+1)*tileHeight, height); y++ {
			left := t.column*tileWidth - skew*y
			for x := max(0, left); x < min(width, left+tileWidth); x++ {
				i := y*width + x
				v := max(int32(0), min(int32(65535), int32(src[i])*257+gather(&s, x, y)/divisor))
				q := byte(0)
				if v >= 32768 {
					q = 1
				}
				out[i] = q
				s.values[y*stride+x%stride] = v - int32(q)*65535
			}
		}
	}
	lastRow := height - 1
	lastPhase := (width-1+skew*lastRow)/tileWidth + lastRow/tileHeight
	phases := make([][]tile, lastPhase+1)
	for top := 0; top < height; top += tileHeight {
		bottom := min(top+tileHeight, height) - 1
		band := top / tileHeight
		for col := skew * top / tileWidth; col <= (width-1+skew*bottom)/tileWidth; col++ {
			phases[col+band] = append(phases[col+band], tile{col, band})
		}
	}
	workers = min(max(1, workers), lastRow/tileHeight+1)
	if workers == 1 {
		for _, phase := range phases {
			for _, t := range phase {
				work(t)
			}
		}
		return out
	}
	jobs := make(chan tile, workers)
	var phaseDone, poolDone sync.WaitGroup
	poolDone.Add(workers)
	for range workers {
		go func() {
			defer poolDone.Done()
			for t := range jobs {
				work(t)
				phaseDone.Done()
			}
		}()
	}
	for _, phase := range phases {
		phaseDone.Add(len(phase))
		for _, t := range phase {
			jobs <- t
		}
		phaseDone.Wait()
	}
	close(jobs)
	poolDone.Wait()
	return out
}
