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

        // Alignment padding checks (including SDXL Turbo mod8=1 and SDXL Base mod8=4).
        if (ImageHeader.pad(2) != 6 || ImageHeader.pad(8) != 0
                || ImageHeader.pad(404161) != 7 || ImageHeader.pad(402436) != 4
                || ImageHeader.pad(ImageHeader.MAX_HEADER) != 0)
            throw new AssertionError("Wrong alignment pad");

        File tmpDir = java.nio.file.Files.createTempDirectory("nagi-align-").toFile();
        try {
            Transfer transfer = new Transfer((done, total, verifying) -> {});
            byte[] unalignedJson = "{\"a\":1}".getBytes(java.nio.charset.StandardCharsets.UTF_8); // len 7 -> (8+7)%16=15 -> pad 1
            byte[] payload = new byte[]{10, 20, 30, 40};
            ByteBuffer srcBuf = ByteBuffer.allocate(8 + unalignedJson.length + payload.length).order(ByteOrder.LITTLE_ENDIAN);
            srcBuf.putLong(unalignedJson.length).put(unalignedJson).put(payload);
            byte[] srcBytes = srcBuf.array();
            int pad = ImageHeader.pad(unalignedJson.length);
            if (pad != 1) throw new AssertionError("Expected pad 1");
            File dst = new File(tmpDir, "aligned.model");
            long written = transfer.copySafetensors(new ByteArrayInputStream(srcBytes), dst, srcBytes.length, pad);
            if (written != srcBytes.length + pad || dst.length() != written)
                throw new AssertionError("Wrong aligned length");
            byte[] out = java.nio.file.Files.readAllBytes(dst.toPath());
            long newLen = ByteBuffer.wrap(out, 0, 8).order(ByteOrder.LITTLE_ENDIAN).getLong();
            if (newLen != unalignedJson.length + pad || (8 + newLen) % 16 != 0)
                throw new AssertionError("Header not 16-byte aligned");
            if (out[8 + unalignedJson.length] != ' ')
                throw new AssertionError("Missing space padding");
            for (int i = 0; i < payload.length; i++) {
                if (out[8 + (int)newLen + i] != payload[i])
                    throw new AssertionError("Payload corrupted");
            }
            // Also verify already-aligned file (pad=0) passes unchanged.
            byte[] alignedJson = "{\"ab\":1}".getBytes(java.nio.charset.StandardCharsets.UTF_8); // len 8 -> (8+8)%16=0
            ByteBuffer aBuf = ByteBuffer.allocate(8 + alignedJson.length + payload.length).order(ByteOrder.LITTLE_ENDIAN);
            aBuf.putLong(alignedJson.length).put(alignedJson).put(payload);
            byte[] aBytes = aBuf.array();
            File dst2 = new File(tmpDir, "aligned2.model");
            long written2 = transfer.copySafetensors(new ByteArrayInputStream(aBytes), dst2, aBytes.length, 0);
            if (written2 != aBytes.length || !java.util.Arrays.equals(aBytes, java.nio.file.Files.readAllBytes(dst2.toPath())))
                throw new AssertionError("Aligned file altered");
            // Mismatched expectedPad rejects swapped files.
            try {
                transfer.copySafetensors(new ByteArrayInputStream(srcBytes), new File(tmpDir, "bad.model"), srcBytes.length, 0);
                throw new AssertionError("Accepted mismatched pad");
            } catch (Transfer.Problem p) {
                if (!p.getMessage().contains("変更")) throw p;
            }
        } finally {
            File[] files = tmpDir.listFiles();
            if (files != null) for (File f : files) f.delete();
            tmpDir.delete();
        }
        System.out.println("Bounded image header reads, truncation, GGUF, alignment padding and oversized input OK");
    }
}
