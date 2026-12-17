package jp.nagi.chat;

import java.io.*;

// Read no more than the Safetensors header, even for a cloud document with
// unknown length. A GGUF chat file is never an image text encoder.
final class ImageHeader {
    static byte[] read(InputStream stream, long size) throws IOException {
        if (stream == null) throw new Transfer.Problem("ファイルを開けません。");
        try {
            DataInputStream in = new DataInputStream(stream);
            long n = Long.reverseBytes(in.readLong());
            if ((int)n == 0x46554747)
                throw new Transfer.Problem("GGUFは会話用です。画像用の .safetensors を選んでください。");
            if (n < 2 || n > 16L*1024*1024 || size >= 0 && n >= size - 8)
                throw new Transfer.Problem("Safetensorsのヘッダーが不正か、ファイルが不完全です。");
            byte[] header = new byte[(int)n];
            in.readFully(header);
            return header;
        } catch (EOFException e) {
            throw new Transfer.Problem("ファイルが途中で切れています。再取得してください。");
        }
    }
}
