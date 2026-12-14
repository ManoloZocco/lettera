# Tabelle

Una tabella semplice, con intestazione e allineamenti:

| Mese     | Entrate | Uscite | Note               |
| -------- | ------: | :----: | ------------------ |
| Gennaio  |   1.200 |   900  | **buono**          |
| Febbraio |   1.100 |   950  | *così così*        |
| Marzo    |   1.350 |   800  | pioggia e `sole`   |

Una tabella con celle unite, in HTML (Markdown non le conosce):

<table>
<thead>
<tr><th colspan="2">Squadra</th><th rowspan="2">Punti</th></tr>
<tr><th>Città</th><th>Nome</th></tr>
</thead>
<tbody>
<tr><td>Torino</td><td>Granata</td><td rowspan="2">42</td></tr>
<tr><td>Genova</td><td>Rossoblù</td></tr>
<tr><td colspan="3">Totale provvisorio: «da verificare»</td></tr>
</tbody>
</table>

Una tabella senza intestazione:

<table>
<tbody>
<tr><td>alfa</td><td>beta</td></tr>
<tr><td>gamma</td><td>delta</td></tr>
</tbody>
</table>

Dopo le tabelle, un paragrafo finale.
