package com.acme.bla;

import com.acme.blalib.BlaClient;

/* BlaService wraps bla calls. */
public class BlaService {
    private int blaCount;

    public int getBlaCount(int bla) {
        return blaCount + bla;
    }
}
