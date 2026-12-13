package main

import "github.com/acme/blalib/bla"

// BlaConfig holds bla settings.
type BlaConfig struct {
	BlaCount int
}

func newBla(blaCount int) *BlaConfig {
	return &BlaConfig{BlaCount: blaCount}
}

func main() {
	cfg := newBla(1)
	_ = bla.Run(cfg)
}
