---

cardMode: true
aspectRatio: 4:5
background:
  type: gradient
  color: "#1a1a1a"
  gradient:
    from: "#000000"
    to: "#e8f0fe"
    direction: to bottom-right
fonts:
  title: Special Elite
  body: JetBrains Mono
  footer: Inter
fontSize: 22
fontSizeMin: 9
spacing:
  lineHeight: wide
  paragraphGap: compact
alignment: justify
pageNumber:
  enabled: true
  format: current
  position: top-left
header:
  enabled: true
  text: Diario di bordo
  font: Special Elite
footer:
  enabled: true
  text: "12"
  font: Inter
safeMargins:
  top: 52
  bottom: 52
  left: 24
  right: 24
exportOptions:
  format: jpeg
  resolution: 2x
  scope: all
  zip: true
  jpegQuality: 0.7
  watermark:
    enabled: true
    text: "true"
    position: center
    opacity: 0.35

---

<!-- card: {"fontSize":14.5,"hideHeader":true} -->

# Prima

Un **testo** con *stile* e «virgolette».

---

<!-- card: {"title":"Titolo \"suo\"","alignment":"right"} -->

-   uno
    
-   due
    

al centro

---



---

<!-- card: {"bodyFont":"Inter","hideFooter":true,"fontSize":7} -->

> Una citazione.

Con un [indirizzo](https://example.com).