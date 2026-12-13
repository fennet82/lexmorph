package com.acme.bla

import blalib.BlaClient

// bla service
class BlaService(blaUrl: String) {
  val blaTimeout: Int = 30
  def callBla(blaId: Int): Int = blaId + blaTimeout
}
