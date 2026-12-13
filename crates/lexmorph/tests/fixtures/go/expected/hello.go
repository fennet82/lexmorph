package main

import "github.com/acme/blalib/bla"

// HelloConfig holds hello settings.
type HelloConfig struct {
	HelloCount int
}

func newHello(helloCount int) *HelloConfig {
	return &HelloConfig{HelloCount: helloCount}
}

func main() {
	cfg := newHello(1)
	_ = bla.Run(cfg)
}
