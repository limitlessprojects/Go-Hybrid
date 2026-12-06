package main

import "fmt"

// Demonstration: the issue's diagnostic pair. One unit on Saturday
// 31 January 2026 and one unit on Sunday 1 February 2026 fall in
// the same Monday-Sunday week, so the weekly totals of the two
// summaries are identical - but the saved subtotal for that week
// separates them, and the recovered monthly totals differ, as they
// must: January and February each change by one.
func main() {
	var jan31, feb1 Summary
	jan31.Add(DayOfYear(1, 31), 1)
	feb1.Add(DayOfYear(2, 1), 1)
	fmt.Println("weekly totals identical:", jan31.Weekly == feb1.Weekly)
	fmt.Println("extra subtotals identical:", jan31.Extra == feb1.Extra)
	fmt.Println("Jan 31 input -> monthly:", jan31.MonthlyTotals())
	fmt.Println("Feb 1 input  -> monthly:", feb1.MonthlyTotals())
}
