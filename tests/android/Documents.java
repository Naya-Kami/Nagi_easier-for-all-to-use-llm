package jp.nagi.testdocs;

import android.database.Cursor;
import android.database.MatrixCursor;
import android.net.LocalSocket;
import android.net.LocalSocketAddress;
import android.os.CancellationSignal;
import android.os.ParcelFileDescriptor;
import android.provider.DocumentsContract.Document;
import android.provider.DocumentsContract.Root;
import android.provider.DocumentsProvider;

import java.io.*;
import java.nio.charset.StandardCharsets;
import java.util.*;

// Test-only, standalone APK. Android's real system picker reads an explicitly
// supplied set of local fixtures through adb reverse, without a second copy.
public final class Documents extends DocumentsProvider {
    private static final String ROOT = "weights";
    private static final String[] ROOT_COLS = {Root.COLUMN_ROOT_ID, Root.COLUMN_DOCUMENT_ID,
        Root.COLUMN_TITLE, Root.COLUMN_FLAGS, Root.COLUMN_ICON, Root.COLUMN_MIME_TYPES};
    private static final String[] DOC_COLS = {Document.COLUMN_DOCUMENT_ID,
        Document.COLUMN_DISPLAY_NAME, Document.COLUMN_SIZE, Document.COLUMN_MIME_TYPE, Document.COLUMN_FLAGS};
    @Override public boolean onCreate() { return true; }
    @Override public Cursor queryRoots(String[] projection) {
        MatrixCursor c = new MatrixCursor(projection == null ? ROOT_COLS : projection);
        c.newRow().add(Root.COLUMN_ROOT_ID, ROOT).add(Root.COLUMN_DOCUMENT_ID,ROOT)
            .add(Root.COLUMN_TITLE, "Nagi QA").add(Root.COLUMN_FLAGS, Root.FLAG_LOCAL_ONLY)
            .add(Root.COLUMN_ICON, android.R.drawable.ic_menu_view).add(Root.COLUMN_MIME_TYPES,"*/*");
        return c;
    }

    private static LocalSocket connect(String id) throws IOException {
        LocalSocket s = new LocalSocket();
        try {
            s.connect(new LocalSocketAddress("nagi-test-documents"));
            s.setSoTimeout(30000);
            s.getOutputStream().write((id + "\n").getBytes(StandardCharsets.UTF_8));
            return s;
        } catch (IOException e) {
            s.close();
            throw e;
        }
    }
    private static MatrixCursor documents(String match, String[] projection) throws FileNotFoundException {
        MatrixCursor c = new MatrixCursor(projection == null ? DOC_COLS : projection);
        if (ROOT.equals(match)) {
            c.newRow().add(Document.COLUMN_DOCUMENT_ID,ROOT).add(Document.COLUMN_DISPLAY_NAME,"Nagi QA")
                .add(Document.COLUMN_MIME_TYPE,Document.MIME_TYPE_DIR).add(Document.COLUMN_FLAGS,0);
            return c;
        }
        try (LocalSocket s = connect("list");
             BufferedReader reader = new BufferedReader(new InputStreamReader(s.getInputStream(),StandardCharsets.UTF_8))) {
            String line;
            while ((line = reader.readLine()) != null) {
                String[] item = line.split("\t",3);
                if (item.length!=3 || (match!=null && !item[0].equals(match))) continue;
                c.newRow().add(Document.COLUMN_DOCUMENT_ID,item[0]).add(Document.COLUMN_DISPLAY_NAME,item[2])
                    .add(Document.COLUMN_SIZE,Long.parseLong(item[1])).add(Document.COLUMN_MIME_TYPE,"application/octet-stream")
                    .add(Document.COLUMN_FLAGS,0);
            }
        } catch (IOException e) { throw new FileNotFoundException(e.toString()); }
        return c;
    }
    @Override public Cursor queryDocument(String id,String[] columns) throws FileNotFoundException {
        return documents(id,columns);
    }
    @Override public Cursor queryChildDocuments(String parent, String[] columns,String order) throws FileNotFoundException {
        if (!ROOT.equals(parent)) throw new FileNotFoundException();
        return documents(null, columns);
    }
    @Override public ParcelFileDescriptor openDocument(String id, String mode, CancellationSignal signal)
            throws FileNotFoundException {
        if (!"r".equals(mode) || !id.matches("[a-f0-9]{16}")) throw new FileNotFoundException();
        try (Cursor info = queryDocument(id, new String[]{Document.COLUMN_SIZE})) {
            if (!info.moveToFirst()) throw new FileNotFoundException();
            long size = info.getLong(0);
            ParcelFileDescriptor[] pair = ParcelFileDescriptor.createReliablePipe();
            new Thread(() -> copy(id, size, pair[1]), "NagiDocs").start();
            return pair[0];
        } catch (IOException e) {throw new FileNotFoundException(e.toString());}
    }

    private static void copy(String id, long size, ParcelFileDescriptor writer) {
        long count = 0;
        try (LocalSocket s = connect(id)) {
            InputStream source = s.getInputStream();
            OutputStream out = new ParcelFileDescriptor.AutoCloseOutputStream(writer);
            byte[] buffer = new byte[128 * 1024];
            while (count < size) {
                int n = source.read(buffer, 0, (int)Math.min(size - count, buffer.length));
                if (n < 0) throw new EOFException();
                out.write(buffer, 0, n);
                count += n;
            }
            out.close();
            s.getOutputStream().write((count + "\n").getBytes(StandardCharsets.US_ASCII));
        } catch (IOException e) {
            try { writer.closeWithError("Document interrupted after " + count + " bytes"); }
            catch (IOException ignored) {}
        }
    }
}
