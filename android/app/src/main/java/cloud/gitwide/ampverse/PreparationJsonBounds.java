package cloud.gitwide.ampverse;

/** Iterative standard-JSON preflight before Android's recursive, lenient parser. */
final class PreparationJsonBounds {
    static final int MAX_DEPTH=64;
    private static final int MAX_NUMBER_CHARS=128;
    private static final byte OBJECT_START=0,OBJECT_KEY=1,OBJECT_COLON=2,OBJECT_VALUE=3,OBJECT_NEXT=4,
        ARRAY_START=5,ARRAY_VALUE=6,ARRAY_NEXT=7;
    private final String raw;
    private final byte[] states=new byte[MAX_DEPTH];
    private int position,depth;
    private boolean rootSeen;
    private PreparationJsonBounds(String raw) { this.raw=raw; }
    static void check(String raw) { new PreparationJsonBounds(raw).check(); }
    static org.json.JSONObject object(String raw) throws org.json.JSONException {
        check(raw);
        return new org.json.JSONObject(raw);
    }
    private void check() {
        while(true) {
            whitespace();
            if(depth==0) {
                if(!rootSeen) {
                    if(position==raw.length()||raw.charAt(position)!='{') throw invalid();
                    rootSeen=true; position++; push(OBJECT_START); continue;
                }
                if(position!=raw.length()) throw invalid();
                return;
            }
            if(position==raw.length()) throw invalid();
            char c=raw.charAt(position);
            byte state=states[depth-1];
            switch(state) {
                case OBJECT_START,OBJECT_KEY -> {
                    if(state==OBJECT_START&&c=='}') { depth--; position++; }
                    else { string(); states[depth-1]=OBJECT_COLON; }
                }
                case OBJECT_COLON -> {
                    if(c!=':') throw invalid();
                    position++; states[depth-1]=OBJECT_VALUE;
                }
                case OBJECT_VALUE,ARRAY_START,ARRAY_VALUE -> {
                    if(state==ARRAY_START&&c==']') { depth--; position++; }
                    else { states[depth-1]=state==OBJECT_VALUE?OBJECT_NEXT:ARRAY_NEXT; value(); }
                }
                case OBJECT_NEXT -> {
                    if(c=='}') { depth--; position++; }
                    else if(c==',') { position++; states[depth-1]=OBJECT_KEY; }
                    else throw invalid();
                }
                case ARRAY_NEXT -> {
                    if(c==']') { depth--; position++; }
                    else if(c==',') { position++; states[depth-1]=ARRAY_VALUE; }
                    else throw invalid();
                }
                default -> throw invalid();
            }
        }
    }
    private void push(byte state) {
        if(depth==MAX_DEPTH) throw new IllegalArgumentException("Source preparation exceeds 64 nested JSON containers.");
        states[depth++]=state;
    }
    private void value() {
        char c=raw.charAt(position);
        if(c=='{') { position++; push(OBJECT_START); }
        else if(c=='[') { position++; push(ARRAY_START); }
        else if(c=='"') string();
        else if(c=='t') literal("true");
        else if(c=='f') literal("false");
        else if(c=='n') literal("null");
        else if(c=='-'||digit(c)) number();
        else throw invalid();
    }
    private void string() {
        if(raw.charAt(position++)!='"') throw invalid();
        while(position<raw.length()) {
            char c=raw.charAt(position++);
            if(c=='"') return;
            if(c<0x20) throw invalid();
            if(c=='\\') {
                if(position==raw.length()) throw invalid();
                char escape=raw.charAt(position++);
                if(escape=='u') {
                    for(int n=0;n<4;n++) {
                        if(position==raw.length()) throw invalid();
                        char hex=raw.charAt(position++);
                        if(!(digit(hex)||hex>='a'&&hex<='f'||hex>='A'&&hex<='F')) throw invalid();
                    }
                } else if("\"\\/bfnrt".indexOf(escape)<0) throw invalid();
            }
        }
        throw invalid();
    }
    private void literal(String token) {
        if(!raw.startsWith(token,position)) throw invalid();
        position+=token.length();
    }
    private void number() {
        int start=position;
        if(raw.charAt(position)=='-') position++;
        if(position==raw.length()) throw invalid();
        if(raw.charAt(position)=='0') position++;
        else {
            if(raw.charAt(position)<'1'||raw.charAt(position)>'9') throw invalid();
            digits();
        }
        if(position<raw.length()&&raw.charAt(position)=='.') { position++; requiredDigits(); }
        if(position<raw.length()&&(raw.charAt(position)=='e'||raw.charAt(position)=='E')) {
            position++;
            if(position<raw.length()&&(raw.charAt(position)=='+'||raw.charAt(position)=='-')) position++;
            requiredDigits();
        }
        if(position-start>MAX_NUMBER_CHARS) throw new IllegalArgumentException("Source preparation number exceeds the supported length.");
    }
    private void requiredDigits() {
        if(position==raw.length()||!digit(raw.charAt(position))) throw invalid();
        digits();
    }
    private void digits() { while(position<raw.length()&&digit(raw.charAt(position))) position++; }
    private static boolean digit(char c) { return c>='0'&&c<='9'; }
    private void whitespace() {
        while(position<raw.length()) {
            char c=raw.charAt(position);
            if(c!=' '&&c!='\t'&&c!='\r'&&c!='\n') break;
            position++;
        }
    }
    private IllegalArgumentException invalid() {
        return new IllegalArgumentException("Source preparation JSON is invalid at character "+position+".");
    }
}
