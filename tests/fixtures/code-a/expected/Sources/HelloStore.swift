import BlaKit

// hello store
struct HelloStore {
    var helloCount: Int
    func addHello(helloAmount: Int) -> Int { return helloCount + helloAmount }
}
