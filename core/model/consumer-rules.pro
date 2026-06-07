# Allow R8 to aggressively strip unused debug settings and dead code downstream
-assumevalues class co.dmnk.filmic.model.DebugSettings {
    *** isDebugModeEnabled() return false;
}
