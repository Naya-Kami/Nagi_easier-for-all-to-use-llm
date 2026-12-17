package jp.nagi.chat;

import java.io.*;
import java.nio.*;

final class ImageHeaderCheck {
    private static void reject(byte[] data, String expected) throws Exception {
        try {
            ImageHeader.read(new ByteArrayInputStream(data),-1);
            throw new AssertionError("Invalid header accepted");
        } catch (Transfer.Problem p) {
            if (!p.getMessage().contains(expected)) throw p;
        }
    }
    public static void main(String[] args) throws Exception {
        byte[] data=ByteBuffer.allocate(24).order(ByteOrder.LITTLE_ENDIAN)
            .putLong(8).putLong(0).putLong(2).array();
        for (long size : new long[]{-1,24,4_265_146_304L}) {
            InputStream in=new ByteArrayInputStream(data);
            if (ImageHeader.read(in,size).length!=8 || in.available()!=8)
                throw new AssertionError("Probed the payload");
        }
        reject(new byte[]{1,2,3},"途中");
        reject(new byte[]{'G','G','U','F',3,0,0,0},"GGUF");
        reject(ByteBuffer.allocate(8).putLong(-1).array(),"ヘッダー");
        reject(ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN).putLong(256).array(),"途中");
        reject(ByteBuffer.allocate(8).order(ByteOrder.LITTLE_ENDIAN).putLong(16_777_217).array(),"ヘッダー");
        System.out.println("Bounded image header reads, truncation, GGUF and oversized input OK");
    }
}
