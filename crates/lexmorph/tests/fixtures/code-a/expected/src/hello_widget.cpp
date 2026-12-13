#include <bla/api.hpp>
namespace app {
// hello widget
class HelloWidget {
public:
  int helloSize;
  int render(int helloScale) { return helloSize * helloScale; }
};
}
