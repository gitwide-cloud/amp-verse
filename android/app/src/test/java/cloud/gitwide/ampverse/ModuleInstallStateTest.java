package cloud.gitwide.ampverse;
import org.junit.Test;
import static org.junit.Assert.*;
public class ModuleInstallStateTest {
 @Test public void includedInFullIsInstalledWithoutASeparateApk(){assertEquals(ModuleInstallState.INSTALLED,ModuleInstallState.resolve(true,61,-1,61,true));}
 @Test public void fullCannotHideAnOutdatedSeparatelyLaunchedCompanion(){assertEquals(ModuleInstallState.UPDATE_AVAILABLE,ModuleInstallState.resolve(true,61,60,61,true));}
 @Test public void bundledVersionCanNeedTheBaseAppUpdate(){assertEquals(ModuleInstallState.UPDATE_AVAILABLE,ModuleInstallState.resolve(true,61,-1,62,true));}
 @Test public void missingAndInstalledCompanionsAreDistinct(){assertEquals(ModuleInstallState.AVAILABLE,ModuleInstallState.resolve(false,61,-1,62,true));assertEquals(ModuleInstallState.INSTALLED,ModuleInstallState.resolve(false,61,61,61,true));assertEquals(ModuleInstallState.UPDATE_AVAILABLE,ModuleInstallState.resolve(false,61,60,61,true));}
 @Test public void offlineOrIncompatibleCatalogDoesNotInventAnInstallableUpdate(){assertEquals(ModuleInstallState.INSTALLED,ModuleInstallState.resolve(true,61,-1,0,false));assertEquals(ModuleInstallState.INSTALLED,ModuleInstallState.resolve(false,61,60,62,false));assertEquals(ModuleInstallState.AVAILABLE,ModuleInstallState.resolve(false,61,-1,0,false));}
}
