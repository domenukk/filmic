package co.dmnk.filmic

import android.os.Build
import android.view.WindowManager
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.w3c.dom.Element
import java.nio.file.Files
import java.nio.file.Path
import javax.xml.parsers.DocumentBuilderFactory

class MainActivityFocusHighlightTest {
    private class FakeViewNode(
        val label: String,
        val isGroup: Boolean,
        children: List<FakeViewNode> = emptyList(),
    ) {
        var defaultFocusHighlightEnabled: Boolean = true
        val childrenList: MutableList<FakeViewNode> = children.toMutableList()
        var hierarchyChildAddedCallback: ((FakeViewNode) -> Unit)? = null

        fun addDynamicChild(child: FakeViewNode) {
            check(isGroup) { "Cannot add child to leaf view $label" }
            childrenList.add(child)
            hierarchyChildAddedCallback?.invoke(child)
        }
    }

    private object FakeFocusHighlightAdapter : MainActivity.Companion.FocusHighlightTreeAdapter<FakeViewNode> {
        override fun disableFocusHighlight(node: FakeViewNode) {
            node.defaultFocusHighlightEnabled = false
        }

        override fun isViewGroup(node: FakeViewNode): Boolean = node.isGroup

        override fun childCount(group: FakeViewNode): Int = group.childrenList.size

        override fun childAt(group: FakeViewNode, index: Int): FakeViewNode? = group.childrenList.getOrNull(index)

        override fun attachHierarchyListener(group: FakeViewNode, onChildAdded: (FakeViewNode) -> Unit) {
            group.hierarchyChildAddedCallback = onChildAdded
        }
    }

    @Test
    fun disableFocusHighlightTreeRecursivelyDisablesDecorContentFlutterViewAndRenderSurface() {
        val flutterSurfaceView = FakeViewNode(label = LABEL_FLUTTER_SURFACE_VIEW, isGroup = false)
        val flutterView = FakeViewNode(
            label = LABEL_FLUTTER_VIEW,
            isGroup = true,
            children = listOf(flutterSurfaceView),
        )
        val contentFrame = FakeViewNode(
            label = LABEL_CONTENT_FRAME,
            isGroup = true,
            children = listOf(flutterView),
        )
        val screenLinear = FakeViewNode(
            label = LABEL_SCREEN_LINEAR,
            isGroup = true,
            children = listOf(contentFrame),
        )
        val decorView = FakeViewNode(
            label = LABEL_DECOR_VIEW,
            isGroup = true,
            children = listOf(screenLinear),
        )

        MainActivity.disableFocusHighlightTree(
            root = decorView,
            sdkInt = Build.VERSION_CODES.O,
            adapter = FakeFocusHighlightAdapter,
        )

        for (node in listOf(decorView, screenLinear, contentFrame, flutterView, flutterSurfaceView)) {
            assertFalse("Expected focus highlight disabled on ${node.label}", node.defaultFocusHighlightEnabled)
        }
        for (group in listOf(decorView, screenLinear, contentFrame, flutterView)) {
            assertNotNull("Expected hierarchy listener on ${group.label}", group.hierarchyChildAddedCallback)
        }
        assertNull(flutterSurfaceView.hierarchyChildAddedCallback)
    }

    @Test
    fun hierarchyListenerImmediatelyDisablesDynamicallyAttachedFlutterViewAndNestedChildren() {
        val contentFrame = FakeViewNode(label = LABEL_CONTENT_FRAME, isGroup = true)
        val decorView = FakeViewNode(
            label = LABEL_DECOR_VIEW,
            isGroup = true,
            children = listOf(contentFrame),
        )

        MainActivity.disableFocusHighlightTree(
            root = decorView,
            sdkInt = API_LEVEL_33,
            adapter = FakeFocusHighlightAdapter,
        )

        val flutterTextureView = FakeViewNode(label = LABEL_FLUTTER_TEXTURE_VIEW, isGroup = false)
        val flutterView = FakeViewNode(
            label = LABEL_FLUTTER_VIEW,
            isGroup = true,
            children = listOf(flutterTextureView),
        )
        assertTrue(flutterView.defaultFocusHighlightEnabled)
        assertTrue(flutterTextureView.defaultFocusHighlightEnabled)

        contentFrame.addDynamicChild(flutterView)

        assertFalse(flutterView.defaultFocusHighlightEnabled)
        assertFalse(flutterTextureView.defaultFocusHighlightEnabled)
        assertNotNull(flutterView.hierarchyChildAddedCallback)

        val dynamicImageSurface = FakeViewNode(label = LABEL_FLUTTER_IMAGE_VIEW, isGroup = false)
        flutterView.addDynamicChild(dynamicImageSurface)
        assertFalse(dynamicImageSurface.defaultFocusHighlightEnabled)
    }

    @Test
    fun disableFocusHighlightTreeIsNoOpBelowApi26() {
        val flutterSurfaceView = FakeViewNode(label = LABEL_FLUTTER_SURFACE_VIEW, isGroup = false)
        val flutterView = FakeViewNode(
            label = LABEL_FLUTTER_VIEW,
            isGroup = true,
            children = listOf(flutterSurfaceView),
        )
        val decorView = FakeViewNode(
            label = LABEL_DECOR_VIEW,
            isGroup = true,
            children = listOf(flutterView),
        )

        for (legacySdk in listOf(Build.VERSION_CODES.N, Build.VERSION_CODES.N_MR1)) {
            MainActivity.disableFocusHighlightTree(
                root = decorView,
                sdkInt = legacySdk,
                adapter = FakeFocusHighlightAdapter,
            )
        }

        assertTrue(decorView.defaultFocusHighlightEnabled)
        assertTrue(flutterView.defaultFocusHighlightEnabled)
        assertTrue(flutterSurfaceView.defaultFocusHighlightEnabled)
        assertNull(decorView.hierarchyChildAddedCallback)
        assertNull(flutterView.hierarchyChildAddedCallback)
    }

    @Test
    fun lightAndNightStylesDeclareDefaultFocusHighlightDisabledOnLaunchAndNormalThemes() {
        val resRoot = resolveAndroidMainResDirectory()
        for (relativeXml in listOf(VALUES_STYLES_REL_PATH, VALUES_NIGHT_STYLES_REL_PATH)) {
            val xmlPath = resRoot.resolve(relativeXml)
            assertTrue("Missing resource file $xmlPath", Files.isRegularFile(xmlPath))
            val themeItems = parseThemeItems(xmlPath)
            for (themeName in listOf(THEME_LAUNCH, THEME_NORMAL)) {
                val items = themeItems[themeName]
                assertNotNull("Expected style $themeName in $relativeXml", items)
                val entry = items?.get(ATTR_DEFAULT_FOCUS_HIGHLIGHT_ENABLED)
                assertNotNull("Missing $ATTR_DEFAULT_FOCUS_HIGHLIGHT_ENABLED in $relativeXml:$themeName", entry)
                assertEquals(EXPECTED_FALSE_LITERAL, entry?.first)
                assertEquals(EXPECTED_TARGET_API_26, entry?.second)
            }
        }
    }

    @Test
    fun displayCutoutModeUsesShortEdgesBelowApi30AndAlwaysOnApi30Plus() {
        assertEquals(
            WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES,
            MainActivity.displayCutoutModeForSdk(Build.VERSION_CODES.P),
        )
        assertEquals(
            WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_SHORT_EDGES,
            MainActivity.displayCutoutModeForSdk(Build.VERSION_CODES.Q),
        )
        assertEquals(
            WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS,
            MainActivity.displayCutoutModeForSdk(Build.VERSION_CODES.R),
        )
        assertEquals(
            WindowManager.LayoutParams.LAYOUT_IN_DISPLAY_CUTOUT_MODE_ALWAYS,
            MainActivity.displayCutoutModeForSdk(API_LEVEL_33),
        )
    }

    @Test
    fun allThemeStylesDeclareTransparentEdgeToEdgeSystemBarsAndNoContrastScrim() {
        val resRoot = resolveAndroidMainResDirectory()
        for (relativeXml in listOf(VALUES_STYLES_REL_PATH, VALUES_NIGHT_STYLES_REL_PATH)) {
            val xmlPath = resRoot.resolve(relativeXml)
            val themeItems = parseThemeItems(xmlPath)
            for (themeName in listOf(THEME_LAUNCH, THEME_NORMAL)) {
                val items = themeItems[themeName]
                assertNotNull("Expected style $themeName in $relativeXml", items)
                assertEquals(
                    EXPECTED_TRUE_LITERAL to EXPECTED_TARGET_API_21,
                    items?.get(ATTR_WINDOW_DRAWS_SYSTEM_BAR_BACKGROUNDS),
                )
                assertEquals(
                    EXPECTED_TRANSPARENT_COLOR to EXPECTED_TARGET_API_21,
                    items?.get(ATTR_STATUS_BAR_COLOR),
                )
                assertEquals(
                    EXPECTED_TRANSPARENT_COLOR to EXPECTED_TARGET_API_21,
                    items?.get(ATTR_NAVIGATION_BAR_COLOR),
                )
                assertEquals(
                    EXPECTED_CUTOUT_SHORT_EDGES to EXPECTED_TARGET_API_28,
                    items?.get(ATTR_CUTOUT_MODE),
                )
                assertEquals(
                    EXPECTED_FALSE_LITERAL to EXPECTED_TARGET_API_29,
                    items?.get(ATTR_ENFORCE_STATUS_BAR_CONTRAST),
                )
                assertEquals(
                    EXPECTED_FALSE_LITERAL to EXPECTED_TARGET_API_29,
                    items?.get(ATTR_ENFORCE_NAVIGATION_BAR_CONTRAST),
                )
            }
        }
        for (relativeXml in listOf(VALUES_V31_STYLES_REL_PATH, VALUES_NIGHT_V31_STYLES_REL_PATH)) {
            val xmlPath = resRoot.resolve(relativeXml)
            val themeItems = parseThemeItems(xmlPath)
            for (themeName in listOf(THEME_LAUNCH, THEME_NORMAL)) {
                val items = themeItems[themeName]
                assertNotNull("Expected style $themeName in $relativeXml", items)
                assertEquals(
                    EXPECTED_TRUE_LITERAL,
                    items?.get(ATTR_WINDOW_DRAWS_SYSTEM_BAR_BACKGROUNDS)?.first,
                )
                assertEquals(EXPECTED_TRANSPARENT_COLOR, items?.get(ATTR_STATUS_BAR_COLOR)?.first)
                assertEquals(EXPECTED_TRANSPARENT_COLOR, items?.get(ATTR_NAVIGATION_BAR_COLOR)?.first)
                assertEquals(EXPECTED_CUTOUT_ALWAYS, items?.get(ATTR_CUTOUT_MODE)?.first)
                assertEquals(EXPECTED_FALSE_LITERAL, items?.get(ATTR_ENFORCE_STATUS_BAR_CONTRAST)?.first)
                assertEquals(EXPECTED_FALSE_LITERAL, items?.get(ATTR_ENFORCE_NAVIGATION_BAR_CONTRAST)?.first)
            }
        }
    }

    private fun resolveAndroidMainResDirectory(): Path {
        val cwd = Path.of("").toAbsolutePath()
        val candidates = listOf(
            cwd.resolve(CANDIDATE_APP_RES_FROM_MODULE),
            cwd.resolve(CANDIDATE_APP_RES_FROM_ANDROID_ROOT),
            cwd.resolve(CANDIDATE_APP_RES_FROM_FLUTTER_APP),
            cwd.resolve(CANDIDATE_APP_RES_FROM_REPO_ROOT),
        )
        return candidates.firstOrNull { Files.isDirectory(it) }
            ?: error("Unable to locate Android src/main/res from $cwd")
    }

    private fun parseThemeItems(xmlPath: Path): Map<String, Map<String, Pair<String, String>>> {
        val factory = DocumentBuilderFactory.newInstance().apply {
            isNamespaceAware = true
        }
        val doc = Files.newInputStream(xmlPath).use { stream ->
            factory.newDocumentBuilder().parse(stream)
        }
        val styles = doc.getElementsByTagName(TAG_STYLE)
        val result = mutableMapOf<String, Map<String, Pair<String, String>>>()
        for (styleIdx in 0 until styles.length) {
            val styleEl = styles.item(styleIdx) as? Element ?: continue
            val styleName = styleEl.getAttribute(ATTR_NAME)
            val itemNodes = styleEl.getElementsByTagName(TAG_ITEM)
            val itemMap = mutableMapOf<String, Pair<String, String>>()
            for (itemIdx in 0 until itemNodes.length) {
                val itemEl = itemNodes.item(itemIdx) as? Element ?: continue
                val attrName = itemEl.getAttribute(ATTR_NAME)
                val targetApi = itemEl.getAttributeNS(TOOLS_NAMESPACE_URI, ATTR_TARGET_API)
                itemMap[attrName] = itemEl.textContent.trim() to targetApi
            }
            result[styleName] = itemMap
        }
        return result
    }

    private companion object {
        const val API_LEVEL_33 = 33
        const val LABEL_DECOR_VIEW = "DecorView"
        const val LABEL_SCREEN_LINEAR = "ScreenSimpleLinearLayout"
        const val LABEL_CONTENT_FRAME = "ContentFrameLayout"
        const val LABEL_FLUTTER_VIEW = "FlutterView"
        const val LABEL_FLUTTER_SURFACE_VIEW = "FlutterSurfaceView"
        const val LABEL_FLUTTER_TEXTURE_VIEW = "FlutterTextureView"
        const val LABEL_FLUTTER_IMAGE_VIEW = "FlutterImageView"
        const val VALUES_STYLES_REL_PATH = "values/styles.xml"
        const val VALUES_NIGHT_STYLES_REL_PATH = "values-night/styles.xml"
        const val VALUES_V31_STYLES_REL_PATH = "values-v31/styles.xml"
        const val VALUES_NIGHT_V31_STYLES_REL_PATH = "values-night-v31/styles.xml"
        const val THEME_LAUNCH = "LaunchTheme"
        const val THEME_NORMAL = "NormalTheme"
        const val TAG_STYLE = "style"
        const val TAG_ITEM = "item"
        const val ATTR_NAME = "name"
        const val ATTR_TARGET_API = "targetApi"
        const val TOOLS_NAMESPACE_URI = "http://schemas.android.com/tools"
        const val ATTR_DEFAULT_FOCUS_HIGHLIGHT_ENABLED = "android:defaultFocusHighlightEnabled"
        const val ATTR_WINDOW_DRAWS_SYSTEM_BAR_BACKGROUNDS = "android:windowDrawsSystemBarBackgrounds"
        const val ATTR_STATUS_BAR_COLOR = "android:statusBarColor"
        const val ATTR_NAVIGATION_BAR_COLOR = "android:navigationBarColor"
        const val ATTR_CUTOUT_MODE = "android:windowLayoutInDisplayCutoutMode"
        const val ATTR_ENFORCE_STATUS_BAR_CONTRAST = "android:enforceStatusBarContrast"
        const val ATTR_ENFORCE_NAVIGATION_BAR_CONTRAST = "android:enforceNavigationBarContrast"
        const val EXPECTED_TRUE_LITERAL = "true"
        const val EXPECTED_FALSE_LITERAL = "false"
        const val EXPECTED_TRANSPARENT_COLOR = "@android:color/transparent"
        const val EXPECTED_CUTOUT_SHORT_EDGES = "shortEdges"
        const val EXPECTED_CUTOUT_ALWAYS = "always"
        const val EXPECTED_TARGET_API_21 = "21"
        const val EXPECTED_TARGET_API_26 = "26"
        const val EXPECTED_TARGET_API_28 = "28"
        const val EXPECTED_TARGET_API_29 = "29"
        const val CANDIDATE_APP_RES_FROM_MODULE = "src/main/res"
        const val CANDIDATE_APP_RES_FROM_ANDROID_ROOT = "app/src/main/res"
        const val CANDIDATE_APP_RES_FROM_FLUTTER_APP = "android/app/src/main/res"
        const val CANDIDATE_APP_RES_FROM_REPO_ROOT = "flutter_app/android/app/src/main/res"
    }
}
