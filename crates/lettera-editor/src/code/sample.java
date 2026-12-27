package it.lettera.voci;
import java.util.List;
/** Una voce. */
@Entity(name = "voce")
public final class Voce<T> extends Base implements Runnable {
  private static final int LIMITE = 42;
  private String nome = "a\n";
  public Voce(String nome) { this.nome = nome; }
  @Override
  public void run() throws Exception {
    for (int i = 0; i < LIMITE; i++) {
      if (nome == null || i % 2 == 0) continue;
      System.out.println("ciao " + nome.length() + 'c');
    }
    List<String> voci = new ArrayList<>();
    boolean vero = true; // fine
    double d = 1.5;
    return;
  }
}
interface Apribile { void apri(); }
