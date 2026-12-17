package jp.nagi.chat;

import java.io.*;
import java.net.URL;
import java.nio.file.Files;
import java.security.cert.Certificate;
import java.util.Arrays;
import javax.net.ssl.HttpsURLConnection;

// Tests the same HTTPS redirect/range path used on Android, with no network.
final class DownloadCheck {
    static final byte[] ABC = {97, 98, 99};
    static final String SHA = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    static final Transfer QUIET = new Transfer((done,total,verify) -> {});
    interface Action { void run() throws Exception; }
    static void expectFailure(Action task) throws Exception {
        try {
            task.run();
            throw new AssertionError("unexpected success");
        } catch (IOException expected) {}
    }
    static void verify(boolean condition) {
        if (!condition) throw new AssertionError();
    }

    static final class Response extends HttpsURLConnection {
        final byte[] data;
        final String header;
        long size;
        boolean disconnected;
        Response(int code, String header, byte... data) throws Exception {
            super(new URL(QwenDownload.SOURCE));
            responseCode=code;
            this.header=header;
            this.data=data;
            this.size=data.length;
        }
        public int getResponseCode() { return responseCode; }
        public String getHeaderField(String key) {
            return key.equals("Content-Range") || key.equals("Location") ? header : null;
        }
        public long getContentLengthLong() { return size; }
        public InputStream getInputStream() { return new ByteArrayInputStream(data); }
        public void disconnect() { disconnected=true; }
        public boolean usingProxy() { return false; }
        public void connect() {}
        public String getCipherSuite() { return null; }
        public Certificate[] getLocalCertificates() { return null; }
        public Certificate[] getServerCertificates() { return null; }
    }

    public static void main(String[] args) throws Exception {
        File tmp = File.createTempFile("nagi-", ".part");
        try {
            Transfer.checkSpace(Transfer.RESERVE+QwenDownload.BYTES, QwenDownload.BYTES);
            expectFailure(() -> Transfer.checkSpace(Transfer.RESERVE+QwenDownload.BYTES-1, QwenDownload.BYTES));
            expectFailure(() -> Transfer.checkSpace(Transfer.RESERVE-1, -1));
            // Stop midway through a known-length response, then resume over a redirect.
            Response broken = new Response(200,null, (byte)97);
            broken.size=3;
            expectFailure(() -> QwenDownload.receive(tmp, QUIET, 3, SHA, url -> broken));
            verify(broken.disconnected && tmp.length()==1);
            Response redirect = new Response(302,"https://cas-bridge.xethub.hf.co/file");
            Response remainder = new Response(206,"bytes 1-2/3", (byte)98,(byte)99);
            boolean[] checked = {false};
            QwenDownload.receive(tmp,new Transfer((n,t,v) -> {if(v && n==3) checked[0]=true;}),
                3,SHA,url -> url.getHost().equals("huggingface.co") ? redirect : remainder);
            verify(redirect.disconnected && remainder.disconnected && checked[0]);
            verify("bytes=1-".equals(redirect.getRequestProperty("Range")));
            verify("bytes=1-".equals(remainder.getRequestProperty("Range")));
            verify(Arrays.equals(ABC, Files.readAllBytes(tmp.toPath())));
            // Restart after transfer but before registration. No network required.
            QwenDownload.receive(tmp,QUIET,3,SHA,url -> {throw new AssertionError();});
            expectFailure(() -> QwenDownload.receive(tmp,QUIET,3,SHA.replace('a','f'),
                url -> {throw new AssertionError();}));
            verify(!tmp.exists());
            Files.write(tmp.toPath(),new byte[]{97});
            for (Response invalid : new Response[]{
                    new Response(200,null,ABC), new Response(206,"bytes 0-2/3",ABC),
                    new Response(206,"bytes 1-2/3",ABC), new Response(416,null),
                    new Response(302,"http://huggingface.co/other"),
                    new Response(302,"https://huggingface.co.example.invalid/file"),
                    new Response(302,"https://huggingface.co/loop"), new Response(404,null)}) {
                expectFailure(() -> QwenDownload.receive(tmp,QUIET,3,SHA,url->invalid));
                verify(invalid.disconnected && tmp.length()==1);
            }
            Transfer stopped = new Transfer((n,t,v)->{});
            stopped.cancel();
            expectFailure(() -> QwenDownload.receive(tmp,stopped,3,SHA,url -> {throw new AssertionError();}));
            verify(tmp.length()==1);
            QwenDownload.discard(tmp);
            Response chunked = new Response(200,null,ABC);
            chunked.size=-1;
            QwenDownload.receive(tmp,QUIET,3,SHA,url->chunked);
            verify(tmp.length()==3);
            expectFailure(() -> QUIET.copy(new ByteArrayInputStream(ABC),tmp,0,2));
            expectFailure(() -> QUIET.copy(new ByteArrayInputStream(ABC),tmp,0,4));
            verify(QUIET.copy(new ByteArrayInputStream(ABC),tmp,0,-1)==3);
            // Offsets and Content-Range beyond signed 32-bit.
            try (RandomAccessFile sparse = new RandomAccessFile(tmp, "rw")) {
                sparse.setLength(QwenDownload.BYTES-1);
            }
            Response huge=new Response(206,"bytes 2740937887-2740937887/2740937888");
            huge.size=1;
            expectFailure(() -> QwenDownload.fetch(tmp,stopped));
            expectFailure(() -> QwenDownload.receive(tmp,QUIET,QwenDownload.BYTES,SHA,url -> huge));
            verify("bytes=2740937887-".equals(huge.getRequestProperty("Range")));
            verify(tmp.length()==QwenDownload.BYTES-1);
            System.out.println("HTTPS, resume, cancellation, SHA-256, space, truncation and 64-bit offsets OK");
        } finally { tmp.delete(); }
    }
}
