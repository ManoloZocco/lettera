// Package voci conta.
package voci
import (
	"fmt"
	str "strings"
)
const Limite = 42
type Voce struct {
	Nome  string
	Conto int
}
type Lettore interface { Leggi(p []byte) (n int, err error) }
func (v *Voce) Conta(testo string) (int, error) {
	parole := str.Fields(testo)
	for i, p := range parole {
		if p == "" || i > Limite { continue }
		fmt.Printf("%s\n", p)
	}
	mappa := map[string]int{"a": 1, "b": 0x2}
	defer chiudi()
	go func() { canale <- true }()
	var x float64 = 1.5
	return len(mappa), nil
}
