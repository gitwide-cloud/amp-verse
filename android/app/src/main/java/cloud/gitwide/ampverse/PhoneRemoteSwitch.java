package cloud.gitwide.ampverse;
import java.io.IOException;
/** A prepared remote switch is admissible only for its original live source intent. */
final class PhoneRemoteSwitch {
 final long command,source,deadline;
 PhoneRemoteSwitch(long command,long source,long deadline){this.command=command;this.source=source;this.deadline=deadline;}
 boolean current(long currentCommand,long currentSource,boolean authorized,long now){return authorized&&command==currentCommand&&source==currentSource&&now<deadline;}
 void require(long currentCommand,long currentSource,boolean authorized,long now)throws IOException{if(!current(currentCommand,currentSource,authorized,now))throw new IOException("Phone source changed or the request expired; current playback was kept");}
}
