package cloud.gitwide.ampverse;
import org.junit.Test;import static org.junit.Assert.*;
public class PhoneRemotePolicyTest {
 @Test public void noSourceAndPasswordConfigurationDoNotOpenControls(){PhoneRemotePolicy p=new PhoneRemotePolicy();assertFalse(p.shouldRun());p.configure(true,"local");assertFalse(p.shouldRun());assertEquals("local",p.password());}
 @Test public void confirmedBroadcastMakesControlsAvailableAndLossClosesThem(){PhoneRemotePolicy p=new PhoneRemotePolicy();p.onAir(true);assertTrue(p.shouldRun());assertEquals("",p.password());p.onAir(false);assertFalse(p.shouldRun());p.onAir(true);assertTrue(p.shouldRun());}
 @Test public void explicitDisableSurvivesNewBroadcastUntilLocallyAllowed(){PhoneRemotePolicy p=new PhoneRemotePolicy();p.onAir(true);p.configure(false,"");assertFalse(p.shouldRun());p.onAir(false);p.onAir(true);assertFalse(p.shouldRun());p.configure(true,"new-local");assertTrue(p.shouldRun());assertEquals("new-local",p.password());}
 @Test public void permissionToggleKeepsPasswordAndExplicitDeleteWorksWhileDisabled(){PhoneRemotePolicy p=new PhoneRemotePolicy();p.configure(true,"fixture");p.configure(false,null);assertFalse(p.allowed());assertEquals("fixture",p.password());p.configure(true,null);assertTrue(p.allowed());assertEquals("fixture",p.password());p.configure(false,"");assertFalse(p.allowed());assertEquals("",p.password());}
}
