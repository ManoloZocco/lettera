#include <vector>
#define LIMITE 42
/* Un blocco */
namespace lettera {
template <typename T> class Voce : public Base {
 public:
  explicit Voce(const std::string& nome) : nome_(nome) {}
  virtual ~Voce() = default;
  int conta(char c) const { return nome_.size() + 'a'; }
 private:
  std::string nome_;
};
}  // namespace lettera
struct Punto { float x; double y; };
enum Colore { ROSSO, BLU = 2 };
static unsigned int somma(int a, int *b) {
  for (int i = 0; i < 10; ++i) {
    if (a == *b && b != nullptr) return a->x + 0x1F;
  }
  printf("%d\n", a);
  auto p = new Punto{1.5f, 2.0};
  return sizeof(Punto);
}
