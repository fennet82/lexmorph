package com.acme.bla

import blalib.BlaClient

// hello service
class HelloService(helloUrl: String) {
  val helloTimeout: Int = 30
  def callHello(helloId: Int): Int = helloId + helloTimeout
}
