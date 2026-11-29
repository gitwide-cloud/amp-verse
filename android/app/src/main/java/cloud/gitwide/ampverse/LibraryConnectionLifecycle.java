package cloud.gitwide.ampverse;

import java.util.Objects;

/** Local lifecycle admission only: no timers, network requests, or automatic retry. */
final class LibraryConnectionLifecycle {
    /** Returning to the app does not retry a failed or already-live subscription. */
    static final class Startup {
        private boolean begun;
        synchronized boolean begin(){if(begun)return false;begun=true;return true;}
    }
    /** One worker drains actual requests, retaining the latest request made during a probe. */
    static final class Requests {
        private boolean running,pending,networkEdge;
        synchronized boolean request(boolean edge) {
            pending=true;networkEdge=edge;
            if(running)return false;
            running=true;return true;
        }
        synchronized Boolean next() {
            if(!pending){running=false;return null;}
            pending=false;return networkEdge;
        }
    }
    /** Default-network handover can report the old network's loss after the new availability. */
    static final class Networks<T> {
        private T current;
        private boolean initialNotification;
        Networks(T initial){current=initial;initialNotification=initial!=null;}
        synchronized boolean available(T network) {
            boolean initial=initialNotification&&Objects.equals(current,network);
            initialNotification=false;current=network;return !initial;
        }
        synchronized boolean lost(T network) {
            if(!Objects.equals(current,network))return false;
            current=null;initialNotification=false;return true;
        }
    }
}
