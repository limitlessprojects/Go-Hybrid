
package main
import "net/http"
func main() {
    handler := func(w http.ResponseWriter, r *http.Request) {
        w.Write([]byte("ok"))
    }
    // Error: hy-emit should wrap handler in http.HandlerFunc(handler)
    // but might emit it bare if it's a variable/alias/arg
    http.Handle("/", handler)
}
