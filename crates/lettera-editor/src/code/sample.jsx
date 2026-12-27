import { useState } from "react";
export function Pulsante({ nome, onClick }) {
  const [aperto, setAperto] = useState(false);
  // Apre e chiude
  return (
    <div className="scheda" onClick={() => setAperto(!aperto)}>
      Testo libero {nome}
      {aperto && <Icona.Chiudi size={12} {...altro} />}
      <br />
    </div>
  );
}
