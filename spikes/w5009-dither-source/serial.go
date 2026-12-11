package main

// Serial returns black-and-white palette indices for a packed grayscale image.
// The extra row and the two side columns absorb diffusion outside the image.
func Serial(src []byte, width, height int) []byte {
	const divisor = 16
	out := make([]byte, len(src))
	stride := width + 2
	sum := make([]int32, (height+1)*stride)
	for y := 0; y < height; y++ {
		for x := 0; x < width; x++ {
			i := y*width + x
			p := y*stride + x + 1
			v := max(int32(0), min(int32(65535), int32(src[i])*257+sum[p]/divisor))
			q := byte(0)
			if v >= 32768 {
				q = 1
			}
			out[i] = q
			e := v - int32(q)*65535
			sum[p+1] += 7 * e
			sum[p+stride-1] += 3 * e
			sum[p+stride] += 5 * e
			sum[p+stride+1] += 1 * e
		}
	}
	return out
}
