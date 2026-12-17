package jp.nagi.chat;

import java.io.*;
import java.nio.file.Files;
import java.util.Arrays;

final class DownloadCheck {
    public static void main(String[] args) throws Exception {
        File tmp = File.createTempFile("nagi-", ".part");
        byte[] data = {97,98,99};
        String sha = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        try {
            QwenDownload.save(new ByteArrayInputStream(data),tmp,3,sha,()->false,(n,t)->{});
            if (!Arrays.equals(data, Files.readAllBytes(tmp.toPath()))) throw new AssertionError();
            for (int i=0;i<4;i++) {
                final int mode=i;
                try {
                    QwenDownload.save(new ByteArrayInputStream(data),tmp,
                        mode==1 ? 4 : mode==2 ? 2 : 3,mode==0 ? sha.replace('a','f') : sha,
                        ()->mode==3,(n,t)->{});
                    throw new AssertionError("failed to reject case "+mode);
                } catch (IOException expected) {}
            }
            System.out.println("Download hashing, truncation, overrun and cancel OK");
        } finally { tmp.delete(); }
    }
}
