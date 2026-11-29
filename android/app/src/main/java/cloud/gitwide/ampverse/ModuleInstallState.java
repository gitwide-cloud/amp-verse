package cloud.gitwide.ampverse;

/** Installation and compatible updates, independent of catalog presentation. */
enum ModuleInstallState {
    INSTALLED("Installed"), UPDATE_AVAILABLE("Update available"), AVAILABLE("Available");
    final String label;
    ModuleInstallState(String label){this.label=label;}
    static ModuleInstallState resolve(boolean bundled,long coreVersion,long companionVersion,long publishedVersion,boolean compatible){
        if(!bundled&&companionVersion<0)return AVAILABLE;
        boolean newer=publishedVersion>0&&((bundled&&publishedVersion>coreVersion)||(companionVersion>=0&&publishedVersion>companionVersion));
        return compatible&&newer?UPDATE_AVAILABLE:INSTALLED;
    }
}
