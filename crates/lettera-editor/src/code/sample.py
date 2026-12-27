"""Conta le parole di ogni capitolo del Tram delle sette."""
from pathlib import Path

OBIETTIVO = 500  # parole al giorno


def conta(cartella: str) -> dict[str, int]:
    """Parole per capitolo, nell'ordine dei file."""
    capitoli = sorted(Path(cartella).glob("*.md"))
    return {c.stem: len(c.read_text(encoding="utf-8").split()) for c in capitoli}


if __name__ == "__main__":
    for nome, parole in conta("Capitoli").items():
        segno = "✓" if parole >= OBIETTIVO else " "
        print(f"{segno} {nome:<16} {parole:>5} parole")

@dataclass
class Lettore(Base, metaclass=Meta):
    """Legge un file."""
    limite: int = 0x2A
    nomi = ["a", 'b', r"\d+", None, True]

    async def leggi(self, *args, **kwargs):
        with open(self.nome, "r") as f:
            testo = await f.read()
        if not testo or len(testo) > self.limite and testo is not None:
            raise ValueError(f"troppo lungo: {len(testo)!r}")
        try:
            return lambda x: x ** 2 + 1.5e3
        except (OSError, KeyError) as errore:
            del self.nomi[0]
            yield errore
