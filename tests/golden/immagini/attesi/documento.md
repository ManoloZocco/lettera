# Immagini

Un'immagine relativa, a dimensione naturale:

![Il lago all'alba](lago.png)

Con didascalia e larghezza al 50%:

![Tramonto sul lago](tramonto.png "Il tramonto")<!-- img:{"width":50,"caption":"Il tramonto, visto dal molo"} -->

Con preimpostazione di larghezza piena:

![Lago, a tutta pagina](lago.png)<!-- img:{"widthPreset":"full","caption":"Il lago, a tutta larghezza"} -->

Un'immagine incorporata (data URI):

![Scacchiera rossa](data:image/png;base64,iVBORw0KGgoAAAANSUhEUgAAACgAAAAUCAIAAABwJOjsAAAAL0lEQVR42mOQ09BARidQEe1kGUYtHv4W080mNNlRi0eAxaP5eNTi0ZJr1OIhZzEA3GNhf7Ux9OkAAAAASUVORK5CYII=)

Un'immagine SVG incorporata, che l'esportazione non sa incorporare:

![Un cerchio](data:image/svg+xml;utf8,%3Csvg%20xmlns%3D%22http%3A%2F%2Fwww.w3.org%2F2000%2Fsvg%22%20width%3D%2250%22%20height%3D%2250%22%3E%3Ccircle%20cx%3D%2225%22%20cy%3D%2225%22%20r%3D%2220%22%2F%3E%3C%2Fsvg%3E)

Un'immagine che manca sul disco:

![Un file che non c'è](non-esiste.png)

Un'immagine remota (l'esportazione non la scarica nei test):

![Remota](https://example.invalid/foto.png)

Un'immagine dentro un elenco:

-   voce con immagine
    
    ![piccola](quadro.png)
-   voce senza