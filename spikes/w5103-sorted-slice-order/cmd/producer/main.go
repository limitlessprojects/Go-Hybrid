package main

import (
	"flag"
	"fmt"
	"os"

	sortedorder "hybridspike/w5103"
)

func main() {
	orderName := flag.String("order", "", "go-cmp or ieee-total")
	output := flag.String("out", "", "corpus output path")
	flag.Parse()
	if *output == "" {
		fmt.Fprintln(os.Stderr, "producer: --out is required")
		os.Exit(2)
	}
	order, err := sortedorder.ParseOrder(*orderName)
	if err != nil {
		fmt.Fprintf(os.Stderr, "producer: %v\n", err)
		os.Exit(2)
	}
	runs := sortedorder.AllRuns()
	sortedRuns := make([][]uint64, len(runs))
	for i, run := range runs {
		sortedRuns[i], err = sortedorder.SortBits(order, run)
		if err != nil {
			fmt.Fprintf(os.Stderr, "producer: sort run %d: %v\n", i, err)
			os.Exit(1)
		}
	}
	if err := sortedorder.WriteCorpus(*output, order, sortedRuns); err != nil {
		fmt.Fprintf(os.Stderr, "producer: write corpus: %v\n", err)
		os.Exit(1)
	}
	fmt.Printf("wrote %d %s runs to %s\n", len(sortedRuns), order, *output)
}
