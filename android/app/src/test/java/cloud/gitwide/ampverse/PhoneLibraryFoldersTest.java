package cloud.gitwide.ampverse;
import java.util.*;
import org.junit.Test;
import static org.junit.Assert.*;
public class PhoneLibraryFoldersTest {
 @Test public void folderTreeShowsChildrenRatherThanFlatteningSubfolders(){List<String> paths=Arrays.asList("primary:Music/EDM/House","primary:Music/EDM/Trance","primary:Music/Rock","primary:Music/EDM/House");assertEquals(Collections.singletonList("primary:Music"),PhoneLibraryFolders.children(paths,""));assertEquals(Arrays.asList("primary:Music/EDM","primary:Music/Rock"),PhoneLibraryFolders.children(paths,"primary:Music"));assertEquals(Arrays.asList("primary:Music/EDM/House","primary:Music/EDM/Trance"),PhoneLibraryFolders.children(paths,"primary:Music/EDM"));}
 @Test public void folderFiltersRespectPathBoundariesAndUpNavigation(){assertTrue(PhoneLibraryFolders.inside("Music/EDM/House","Music/EDM"));assertFalse(PhoneLibraryFolders.inside("Music/EDM extra","Music/EDM"));assertEquals("Music/EDM",PhoneLibraryFolders.parent("Music/EDM/House"));assertEquals("Music",PhoneLibraryFolders.label("primary:Music"));}
}
