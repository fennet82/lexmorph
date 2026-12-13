package com.acme.bla

import com.acme.blalib.BlaClient

// bla repository
class BlaRepo(val blaClient: BlaClient) {
    fun findBla(blaId: Int): Int = blaId
}
