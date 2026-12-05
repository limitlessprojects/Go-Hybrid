package sortedorder

import (
	_ "embed"
	"fmt"
)

//go:embed binding/order_pairing.rs
var goCmpBindingTemplate string

// GenerateRustLookupBinding emits the statically paired GoCmp lookup. The
// runtime descriptor remains necessary at the foreign boundary; this type
// parameter covers the side where both orders are known to generated code.
func GenerateRustLookupBinding(order Order) (string, error) {
	if order != OrderGoCmp {
		return "", fmt.Errorf("no generated lookup binding for %s", order)
	}
	return goCmpBindingTemplate, nil
}
