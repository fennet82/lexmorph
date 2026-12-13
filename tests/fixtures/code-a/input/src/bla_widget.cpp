#include <bla/api.hpp>
namespace app {
// bla widget
class BlaWidget {
public:
  int blaSize;
  int render(int blaScale) { return blaSize * blaScale; }
};
}
