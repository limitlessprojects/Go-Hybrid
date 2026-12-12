import "rust/serde_json"

fn render[t](v t) (string, error) {
    s, err := serde_json.to_string_pretty(v)
    if err != nil {
        return "", err
    }
    return s, nil
}

fn main() {
    doc := serde_json.new_object()
    s, err := render(doc)
    if err != nil {
        return
    }
    println(s)
}
