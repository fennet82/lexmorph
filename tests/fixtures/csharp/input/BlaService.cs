using Acme.Bla;

namespace Acme.App
{
    // BlaService wraps bla calls.
    public class BlaService
    {
        private int blaCount;

        public int GetBlaCount(int bla)
        {
            return blaCount + bla;
        }
    }
}
