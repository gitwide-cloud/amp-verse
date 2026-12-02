package cloud.gitwide.ampverse;

import java.util.concurrent.ConcurrentHashMap;
import java.util.concurrent.CopyOnWriteArraySet;

/** Download events update visible cards; no timer or background catalog checks. */
final class UpdateProgress {
    static final class State {
        final String text; final int percent; final boolean busy;
        State(String text, int percent, boolean busy) { this.text=text; this.percent=percent; this.busy=busy; }
    }
    private static final ConcurrentHashMap<String,State> states=new ConcurrentHashMap<>();
    private static final CopyOnWriteArraySet<Runnable> listeners=new CopyOnWriteArraySet<>();
    private static final java.util.concurrent.atomic.AtomicReference<String> owner=new java.util.concurrent.atomic.AtomicReference<>();
    static boolean begin(String id){return owner.compareAndSet(null,id);}
    static void end(String id){owner.compareAndSet(id,null);}
    static State get(String id) { return states.get(id); }
    static void publish(String id,String text,int percent,boolean busy) {
        State old=states.put(id,new State(text,percent,busy));
        if(old!=null&&old.text.equals(text)&&old.percent==percent&&old.busy==busy)return;
        for(Runnable listener:listeners)listener.run();
    }
    static void listen(Runnable listener){listeners.add(listener);}
    static void unlisten(Runnable listener){listeners.remove(listener);}
}
