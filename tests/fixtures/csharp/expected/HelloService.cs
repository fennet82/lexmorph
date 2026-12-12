using Acme.Bla;

namespace Acme.App
{
    // HelloService wraps hello calls.
    public class HelloService
    {
        private int helloCount;

        public int GetHelloCount(int hello)
        {
            return helloCount + hello;
        }
    }
}
