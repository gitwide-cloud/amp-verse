package cloud.gitwide.ampverse;

import org.junit.Test;
import static org.junit.Assert.*;

public class PreparationJsonObjectTest {
    private static String nested(int depth) {
        return "{\"value\":" + "[".repeat(depth - 1) + "0" + "]".repeat(depth - 1) + "}";
    }
    @Test public void ordinaryNetworkObjectIsUnchanged() throws Exception {
        var value = PreparationJsonBounds.object("{\"version\":1,\"songs\":[{\"name\":\"A [mix] {edit}\"}],\"ok\":true}");
        assertEquals(1, value.getInt("version"));
        assertEquals("A [mix] {edit}", value.getJSONArray("songs").getJSONObject(0).getString("name"));
        assertTrue(value.getBoolean("ok"));
    }
    @Test public void exactContainerBoundaryIsAccepted() throws Exception {
        assertNotNull(PreparationJsonBounds.object(nested(PreparationJsonBounds.MAX_DEPTH)));
    }
    @Test public void oneExtraContainerIsRejectedBeforeRecursiveParsing() {
        assertThrows(IllegalArgumentException.class,
            () -> PreparationJsonBounds.object(nested(PreparationJsonBounds.MAX_DEPTH + 1)));
    }
    @Test public void malformedAndNonObjectNetworkValuesAreRejected() {
        for (String raw : new String[] {"[]", "{\"x\":[1,]}", "{\"x\":true} trailing"}) {
            assertThrows(IllegalArgumentException.class, () -> PreparationJsonBounds.object(raw));
        }
    }
}
