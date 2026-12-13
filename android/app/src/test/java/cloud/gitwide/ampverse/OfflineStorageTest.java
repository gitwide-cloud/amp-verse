package cloud.gitwide.ampverse;

import java.io.File;
import java.io.IOException;
import java.lang.reflect.InvocationTargetException;
import java.lang.reflect.Method;
import java.nio.file.Files;
import org.junit.Rule;
import org.junit.Test;
import org.junit.rules.TemporaryFolder;
import static org.junit.Assert.*;

public class OfflineStorageTest {
    @Rule public TemporaryFolder files = new TemporaryFolder();

    private static File unreadable(File folder) {
        return new File(folder.getPath()) {
            @Override public File[] listFiles() { return null; }
        };
    }
    private static void call(String name, File from, File to) throws Exception {
        Method method = OfflineStorage.class.getDeclaredMethod(name, File.class, File.class);
        method.setAccessible(true);
        try { method.invoke(null, from, to); }
        catch (InvocationTargetException error) {
            if (error.getCause() instanceof IOException) throw (IOException) error.getCause();
            throw error;
        }
    }
    private static void refused(String name, File from, File to) throws Exception {
        try { call(name, from, to); fail("Unreadable folders must stop the move"); }
        catch (IOException expected) { assertTrue(expected.getMessage().contains("Cannot read")); }
    }
    @Test public void copyStopsOnUnreadableSource() throws Exception {
        File source = files.newFolder("source");
        Files.write(new File(source, "song.mp3").toPath(), new byte[]{1,2,3});
        refused("copyTree", unreadable(source), new File(files.getRoot(), "staging"));
        assertArrayEquals(new byte[]{1,2,3}, Files.readAllBytes(new File(source,"song.mp3").toPath()));
    }
    @Test public void verificationStopsOnUnreadableSource() throws Exception {
        refused("verifyTree", unreadable(files.newFolder("source")), files.newFolder("staging"));
    }
    @Test public void mergeStopsOnUnreadableStagingAndKeepsDestination() throws Exception {
        File target = files.newFolder("target");
        Files.write(new File(target,"saved.mp3").toPath(), new byte[]{9});
        refused("merge", unreadable(files.newFolder("staging")), target);
        assertArrayEquals(new byte[]{9}, Files.readAllBytes(new File(target,"saved.mp3").toPath()));
    }
    @Test public void sameNameMergeKeepsBothCopies() throws Exception {
        File target = files.newFolder("target"), staging = files.newFolder("staging");
        Files.write(new File(target,"song.mp3").toPath(), new byte[]{1});
        Files.write(new File(staging,"song.mp3").toPath(), new byte[]{2});
        call("merge",staging,target);
        assertArrayEquals(new byte[]{2},Files.readAllBytes(new File(target,"song.mp3").toPath()));
        File[] kept=target.listFiles((dir,name)->name.startsWith(".kept-"));
        assertNotNull(kept); assertEquals(1,kept.length);
        assertArrayEquals(new byte[]{1},Files.readAllBytes(kept[0].toPath()));
    }
}
