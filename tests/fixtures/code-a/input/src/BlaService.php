<?php
namespace App\Bla;

use Vendor\BlaLib\Client;

// bla service
class BlaService {
    private int $blaCount = 0;
    public function addBla(int $blaStep): int { return $this->blaCount + $blaStep; }
}
