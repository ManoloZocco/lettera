import { useState } from "react";
export function Pulsante({ nome, onClick }: Props): JSX.Element {
  const [aperto, setAperto] = useState<boolean>(false);
  // Apre e chiude
  return (
    <div className="scheda" onClick={() => setAperto(!aperto)}>
      Testo libero {nome}
      {aperto && <Icona.Chiudi size={12} {...altro} />}
      <br />
    </div>
  );
}
