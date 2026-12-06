package cloud.gitwide.ampverse;
import static org.junit.Assert.*;
import org.json.*;
import org.junit.Test;
public final class ContentAdvisoryPatchTest {
  @Test public void manualChangePreservesEveryOtherPreparationField()throws Exception{
    JSONObject original=new JSONObject("{\"source_sha256\":\"source\",\"cue_in\":12,\"loudness\":{\"integrated_lufs\":-18},\"energy_profile\":{\"curve\":[0.2,0.8]},\"manual_cues\":[{\"seconds\":8}]}" );
    String before=original.toString();JSONObject edited=ContentAdvisory.withManual(original,"Explicit");
    assertEquals(before,original.toString());assertTrue(ContentAdvisory.onlyManualChanged(original,edited));
    for(String key:new String[]{"cue_in","source_sha256","loudness","energy_profile","manual_cues"}){
      JSONObject changed=new JSONObject(edited.toString());changed.remove(key);assertFalse(key,ContentAdvisory.onlyManualChanged(original,changed));
    }
  }
  @Test public void legacyNestedMarkingIsPreservedAndCanonicalManualChoiceWins()throws Exception{
    JSONObject old=new JSONObject("{\"extensions\":{\"content_advisory\":\"Clean\",\"artist\":\"Artist\"}}" );
    JSONObject edited=ContentAdvisory.withManual(old,"Explicit");assertTrue(ContentAdvisory.isKnownClean(old));assertTrue(ContentAdvisory.isKnownExplicit(edited));assertTrue(ContentAdvisory.onlyManualChanged(old,edited));
  }
  @Test public void equivalentNumbersDoNotHideChangesToLargeRevisionNumbers()throws Exception{
    JSONObject old=new JSONObject("{\"cue_in\":1.0,\"revision\":9007199254740993}"),same=new JSONObject("{\"content_advisory\":\"Clean\",\"revision\":9007199254740993,\"cue_in\":1}" );
    assertTrue(ContentAdvisory.onlyManualChanged(old,same));same.put("revision",9007199254740992L);assertFalse(ContentAdvisory.onlyManualChanged(old,same));
  }
  @Test public void invalidMarkingsAndOtherMetadataAreRejected()throws Exception{
    JSONObject old=new JSONObject();assertThrows(IllegalArgumentException.class,()->ContentAdvisory.withManual(old,"Maybe"));
    assertFalse(ContentAdvisory.onlyManualChanged(old,new JSONObject().put("content_advisory",JSONObject.NULL)));
    assertFalse(ContentAdvisory.onlyManualChanged(old,new JSONObject().put("content_advisory","Clean").put("bpm",128)));
  }
  @Test public void sharedMergeRetainsLargeCounterConflictsInsteadOfCollapsingThem()throws Exception{
    long phone=9007199254740992L,remote=9007199254740993L;JSONArray conflicts=new JSONArray();
    assertEquals(phone,((Number)SyncMerge.merge(1L,phone,remote,"revision",conflicts)).longValue());
    assertEquals(1,conflicts.length());assertEquals(remote,conflicts.getJSONObject(0).getLong("desktop"));
    assertTrue(SyncMerge.same(new JSONObject("{\"value\":1.0}"),new JSONObject("{\"value\":1}")));
  }
  @Test public void deeplyNestedEqualityIsRefusedWithoutStackOverflow()throws Exception{
    JSONObject a=new JSONObject(),b=new JSONObject(),left=a,right=b;
    for(int i=0;i<70;i++){JSONObject x=new JSONObject(),y=new JSONObject();left.put("next",x);right.put("next",y);left=x;right=y;}
    assertFalse(SyncMerge.same(a,b));
  }
}
