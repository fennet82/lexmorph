import 'package:bla_core/bla_core.dart';

// hello service
class HelloService {
  int helloCount = 0;
  int addHello(int helloStep) => helloCount + helloStep;
}
