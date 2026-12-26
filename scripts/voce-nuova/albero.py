"""L'albero dell'accessibilità dell'app nuova, come lo vede un lettore di schermo su Linux."""
import gi

gi.require_version("Atspi", "2.0")
from gi.repository import Atspi


def scrivi(nodo, livello):
    if nodo is None or livello > 25:
        return
    testo = ""
    try:
        if nodo.get_text_iface():
            testo = Atspi.Text.get_text(nodo, 0, -1)
        stati = [s.value_nick for s in nodo.get_state_set().get_states()]
        utili = [s for s in stati if s in ("focused", "selected", "checked", "expanded", "modal", "editable")]
        print("  " * livello + nodo.get_role_name(), repr(nodo.get_name()), repr(testo), *utili)
        for i in range(nodo.get_child_count()):
            scrivi(nodo.get_child_at_index(i), livello + 1)
    except Exception as errore:
        print("  " * livello + f"errore: {errore}")


scrivania = Atspi.get_desktop(0)
for i in range(scrivania.get_child_count()):
    scrivi(scrivania.get_child_at_index(i), 0)
