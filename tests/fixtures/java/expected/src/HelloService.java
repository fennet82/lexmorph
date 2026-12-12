package com.acme.bla;

import com.acme.blalib.BlaClient;

/* HelloService wraps hello calls. */
public class HelloService {
    private int helloCount;

    public int getHelloCount(int hello) {
        return helloCount + hello;
    }
}
