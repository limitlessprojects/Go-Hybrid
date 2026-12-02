// Repro 1 (A5 Foreign-Callback Backing-Array Race — caught by PCC kernel, missed by unpatched hy-check #5048)
package main

import (
    "net/http"
)

func main() {
    buf := make([]byte, 0, 16)
    http.handle_func("/x", func(w http.ResponseWriter, r *http.Request) {
        _ = append(buf, 1) // MutateInPlace on captured slice backing array inside unmanaged foreign callback
    })
}
