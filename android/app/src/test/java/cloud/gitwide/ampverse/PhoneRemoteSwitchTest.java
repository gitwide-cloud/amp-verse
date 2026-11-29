package cloud.gitwide.ampverse;
import org.junit.Test;import static org.junit.Assert.*;import java.io.IOException;
public class PhoneRemoteSwitchTest {
 private void apply(PhoneRemoteSwitch gate,long command,long source,boolean authorized,long now,int[] mutations)throws Exception{gate.require(command,source,authorized,now);mutations[0]++;}
 @Test public void preparedPlaylistCanApplyOnlyToTheCapturedSource()throws Exception{PhoneRemoteSwitch gate=new PhoneRemoteSwitch(4,8,100);int[] changed={0};apply(gate,4,8,true,99,changed);assertEquals(1,changed[0]);}
 @Test public void sourceChangingAwayAndBackCannotAdmitAnOldPreparation()throws Exception{PhoneRemoteSwitch gate=new PhoneRemoteSwitch(4,8,100);int[] changed={0};try{apply(gate,4,10,true,90,changed);fail("stale source admitted");}catch(IOException expected){}assertEquals(0,changed[0]);}
 @Test public void expiredOrRevokedOrNewerCommandNeverChangesAudio()throws Exception{PhoneRemoteSwitch gate=new PhoneRemoteSwitch(4,8,100);int[] changed={0};for(long[] state:new long[][]{{4,8,1,100},{4,8,0,90},{5,8,1,90}})try{apply(gate,state[0],state[1],state[2]==1,state[3],changed);fail("stale preparation admitted");}catch(IOException expected){}assertEquals(0,changed[0]);}
}
