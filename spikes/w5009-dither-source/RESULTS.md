# Source-driven error diffusion

Experiment for [#5009](https://github.com/limitlessprojects/Go-Hybrid/issues/5009), based on upstream `4cae4a26`.

## Hypotheses recorded before execution

1. A recognizer for one serial row-major Go loop can recover the weighted scatter destinations and integer divisor, then generate a gather kernel. On opaque eight-bit grayscale input and a black-and-white palette, the palette indices must match both the serial source and the Go standard drawer, byte for byte.
2. A certificate derived from those source offsets can establish a legal tile order and bound scratch reuse. An independent checker must reject an unskewed Floyd–Steinberg schedule and a ring of only two 64-pixel tile columns.
3. Changing a supported weight, divisor or edge set must change the generated program and preserve the modified serial result. Moving the division, adding a side effect, or writing outside the recognized stencil must stop generation.

Use a deterministic input corpus spanning tile edges and repeated scratch reuse. Exercise parallel worker counts under the race detector. This experiment measures semantic agreement for an isolated Go source form. It makes no throughput claim.

Prepared with OpenAI Codex.
