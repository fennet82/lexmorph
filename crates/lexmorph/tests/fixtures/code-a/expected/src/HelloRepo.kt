package com.acme.bla

import com.acme.blalib.BlaClient

// hello repository
class HelloRepo(val helloClient: BlaClient) {
    fun findHello(helloId: Int): Int = helloId
}
