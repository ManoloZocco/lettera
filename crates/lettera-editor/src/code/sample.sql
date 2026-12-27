-- Un commento
CREATE TABLE voci (id INTEGER PRIMARY KEY, nome VARCHAR(20) NOT NULL, prezzo DECIMAL DEFAULT 1.5);
INSERT INTO voci VALUES (1, 'uno', NULL);
SELECT v.nome, COUNT(*) AS quante FROM voci v
LEFT JOIN altre a ON a.id = v.id
WHERE v.prezzo > 10 AND v.nome LIKE 'a%' OR attiva = TRUE
GROUP BY v.nome ORDER BY quante DESC LIMIT 5;
/* un blocco */
