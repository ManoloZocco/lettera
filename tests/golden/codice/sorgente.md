# Codice

Un blocco di codice per ciascun linguaggio che l'editor evidenzia (i 37 del gruppo `common` di lowlight), più un blocco senza linguaggio.

## arduino

```arduino
const int led = 13;

void setup() {
  pinMode(led, OUTPUT);
}

void loop() {
  digitalWrite(led, HIGH);
  delay(500);
  digitalWrite(led, LOW);
  delay(500);
}
```

## bash

```bash
#!/usr/bin/env bash
set -euo pipefail

for file in *.txt; do
  echo "Letto: ${file}" # un commento
done
```

## c

```c
#include <stdio.h>

int main(void) {
    printf("Ciao, mondo!\n");
    return 0;
}
```

## cpp

```cpp
#include <iostream>
#include <vector>

template <typename T>
T somma(const std::vector<T>& v) {
    T totale{};
    for (const auto& x : v) totale += x;
    return totale;
}
```

## csharp

```csharp
using System;

namespace Esempio {
    public class Saluto {
        public static void Main(string[] args) {
            Console.WriteLine($"Ciao, {args.Length} argomenti");
        }
    }
}
```

## css

```css
.titolo {
  font-family: "Literata", Georgia, serif;
  color: #1a1a1a;
  margin: 0 auto;
}

@media (max-width: 600px) { .titolo { font-size: 1.2rem; } }
```

## diff

```diff
--- a/lettera.txt
+++ b/lettera.txt
@@ -1,3 +1,3 @@
 Caro amico,
-ti scrivo da lontano.
+ti scrivo da vicino.
 Un abbraccio.
```

## go

```go
package main

import "fmt"

func main() {
	nomi := []string{"Anna", "Bruno"}
	for i, n := range nomi {
		fmt.Printf("%d: %s\n", i, n)
	}
}
```

## graphql

```graphql
query Libro($id: ID!) {
  libro(id: $id) {
    titolo
    autori { nome }
  }
}
```

## ini

```ini
[editor]
tema = carta
dimensione = 14

; un commento
[export]
stile = classico
```

## java

```java
public class Saluto {
    public static void main(String[] args) {
        String nome = "mondo";
        System.out.println("Ciao, " + nome + "!");
    }
}
```

## javascript

```javascript
const somma = (a, b) => a + b;

async function carica(url) {
  const risposta = await fetch(url);
  return risposta.json();
}

console.log(`Totale: ${somma(2, 3)}`);
```

## json

```json
{
  "titolo": "Il quaderno rosso",
  "capitoli": 12,
  "bozza": true,
  "etichette": ["romanzo", "prima stesura"],
  "note": null
}
```

## kotlin

```kotlin
fun main() {
    val nomi = listOf("Anna", "Bruno")
    nomi.forEachIndexed { i, n -> println("$i: $n") }
}
```

## less

```less
@colore: #3b82f6;

.bottone {
  color: @colore;
  &:hover { color: darken(@colore, 10%); }
}
```

## lua

```lua
local function fattoriale(n)
  if n <= 1 then return 1 end
  return n * fattoriale(n - 1)
end

print(fattoriale(5))
```

## makefile

```makefile
CC = gcc
CFLAGS = -Wall -O2

all: programma

programma: main.o
	$(CC) $(CFLAGS) -o $@ $^

clean:
	rm -f *.o programma
```

## markdown

```markdown
# Titolo

Un paragrafo con **grassetto** e un [collegamento](https://example.com).

- voce uno
- voce due
```

## objectivec

```objectivec
#import <Foundation/Foundation.h>

int main(int argc, const char * argv[]) {
    @autoreleasepool {
        NSLog(@"Ciao, %@!", @"mondo");
    }
    return 0;
}
```

## perl

```perl
use strict;
use warnings;

my @nomi = ("Anna", "Bruno");
foreach my $n (@nomi) {
    print "Ciao, $n!\n";
}
```

## php

```php
<?php
function saluta(string $nome): string {
    return "Ciao, {$nome}!";
}

echo saluta("mondo");
```

## php-template

```php-template
<ul>
<?php foreach ($libri as $libro): ?>
  <li><?= htmlspecialchars($libro['titolo']) ?></li>
<?php endforeach; ?>
</ul>
```

## plaintext

```plaintext
Questo è testo semplice.
Nessuna evidenziazione, solo righe
    e rientri.
```

## python

```python
from dataclasses import dataclass

@dataclass
class Libro:
    titolo: str
    pagine: int = 0

    def descrizione(self) -> str:
        return f"{self.titolo} ({self.pagine} pagine)"
```

## python-repl

```python-repl
>>> nomi = ["Anna", "Bruno"]
>>> [n.upper() for n in nomi]
['ANNA', 'BRUNO']
>>> len(nomi)
2
```

## r

```r
voti <- c(7, 8, 6, 9)
media <- mean(voti)
cat("La media è", media, "\n")

df <- data.frame(nome = c("Anna", "Bruno"), voto = c(8, 7))
```

## ruby

```ruby
class Libro
  attr_reader :titolo

  def initialize(titolo)
    @titolo = titolo
  end

  def to_s = "Libro: #{@titolo}"
end

puts Libro.new("Il quaderno rosso")
```

## rust

```rust
use std::collections::HashMap;

fn conta(testo: &str) -> HashMap<String, usize> {
    let mut mappa = HashMap::new();
    for parola in testo.split_whitespace() {
        *mappa.entry(parola.to_lowercase()).or_insert(0) += 1;
    }
    mappa
}
```

## scss

```scss
$colore: #10b981;

.scheda {
  border: 1px solid $colore;
  .titolo { font-weight: 600; }
  &:hover { background: lighten($colore, 40%); }
}
```

## shell

```shell
$ ls -la
total 8
drwxr-xr-x  2 utente  staff   64 14 dic 10:00 .
$ echo "Ciao" | tr a-z A-Z
CIAO
```

## sql

```sql
SELECT l.titolo, COUNT(c.id) AS capitoli
FROM libri AS l
LEFT JOIN capitoli AS c ON c.libro_id = l.id
WHERE l.anno >= 2020
GROUP BY l.titolo
ORDER BY capitoli DESC;
```

## swift

```swift
struct Libro {
    let titolo: String
    var pagine: Int = 0
}

let libro = Libro(titolo: "Il quaderno rosso", pagine: 240)
print("\(libro.titolo): \(libro.pagine)")
```

## typescript

```typescript
interface Libro {
  titolo: string;
  pagine?: number;
}

function descrivi(l: Libro): string {
  return `${l.titolo} (${l.pagine ?? 0} pagine)`;
}
```

## vbnet

```vbnet
Module Saluto
    Sub Main()
        Dim nome As String = "mondo"
        Console.WriteLine("Ciao, " & nome & "!")
    End Sub
End Module
```

## wasm

```wasm
(module
  (func $somma (param $a i32) (param $b i32) (result i32)
    local.get $a
    local.get $b
    i32.add)
  (export "somma" (func $somma)))
```

## xml

```xml
<?xml version="1.0" encoding="UTF-8"?>
<libro anno="2026">
  <titolo>Il quaderno rosso</titolo>
  <!-- un commento -->
  <capitolo numero="1">Inizio</capitolo>
</libro>
```

## yaml

```yaml
titolo: Il quaderno rosso
capitoli: 12
etichette:
  - romanzo
  - bozza
impostazioni: {lingua: it, bozza: true}
```

## senza linguaggio

```
solo testo,
    con rientri
```
