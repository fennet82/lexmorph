<?php
namespace App\Bla;

use Vendor\BlaLib\Client;

// hello service
class HelloService {
    private int $helloCount = 0;
    public function addHello(int $helloStep): int { return $this->helloCount + $helloStep; }
}
