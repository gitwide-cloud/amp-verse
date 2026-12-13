package cloud.gitwide.ampverse;
/** Permission is scoped to a confirmed live broadcast, with a local explicit-disable override. */
final class PhoneRemotePolicy {
 private volatile boolean onAir,disabled;private String password="";
 boolean onAir(boolean value){boolean changed=onAir!=value;onAir=value;return changed;}
 void configure(boolean enabled,String value){if(value!=null&&(value.length()>128||value.chars().anyMatch(c->c<32||c==127)))throw new IllegalArgumentException("Use a phone control password of at most 128 characters");disabled=!enabled;if(value!=null)password=value;}
 boolean allowed(){return !disabled;}
 boolean shouldRun(){return onAir&&!disabled;}
 String password(){return password;}
}
