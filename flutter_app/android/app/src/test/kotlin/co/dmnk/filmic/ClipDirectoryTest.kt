package co.dmnk.filmic

import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.nio.file.Files

class ClipDirectoryTest {
    @get:Rule
    val temporary = TemporaryFolder()

    private val appRootName = "app"
    private val aliasRootName = "data_user_0_alias"
    private val outsideName = "outside_secret"
    private val cacheName = "cache"
    private val videosPath = "files/roll/videos"
    private val escapingPath = "files/../../outside"
    private val symlinkEscapeSubpath = "files/escape_link"

    @Test
    fun keepsTheCacheWhenNoFolderIsRequested() {
        val root = temporary.newFolder(appRootName)
        val cache = File(root, cacheName)
        assertEquals(cache, ClipDirectory.resolve(null, cache, root))
        assertEquals(cache, ClipDirectory.resolve("", cache, root))
    }

    @Test
    fun createsTheRequestedFolderInsideAppStorage() {
        val root = temporary.newFolder(appRootName)
        val requested = File(root, videosPath)
        val resolved = ClipDirectory.resolve(requested.path, File(root, cacheName), root)
        assertEquals(requested.canonicalFile, resolved.canonicalFile)
        assertEquals(requested.normalize(), resolved)
        assertTrue(resolved.isDirectory)
    }

    @Test
    fun preservesSymlinkedRootPrefixWhileMatchingCanonicalTarget() {
        val realRoot = temporary.newFolder(appRootName)
        val aliasRootPath = Files.createSymbolicLink(
            File(temporary.root, aliasRootName).toPath(),
            realRoot.toPath(),
        )
        val aliasRoot = aliasRootPath.toFile()
        val requested = File(aliasRoot, videosPath)
        val resolved = ClipDirectory.resolve(requested.path, File(aliasRoot, cacheName), aliasRoot)
        assertEquals(requested.normalize(), resolved)
        assertEquals(requested.canonicalFile, resolved.canonicalFile)
        assertTrue(resolved.isDirectory)
    }

    @Test(expected = CameraPluginException.InvalidArgument::class)
    fun rejectsFoldersOutsideAppStorage() {
        val root = temporary.newFolder(appRootName)
        ClipDirectory.resolve(File(root, escapingPath).path, File(root, cacheName), root)
    }

    @Test(expected = CameraPluginException.InvalidArgument::class)
    fun rejectsSymlinkEscapingAppStorage() {
        val root = temporary.newFolder(appRootName)
        val outside = temporary.newFolder(outsideName)
        val filesDir = File(root, "files").apply { mkdirs() }
        Files.createSymbolicLink(
            File(filesDir, "escape_link").toPath(),
            outside.toPath(),
        )
        ClipDirectory.resolve(File(root, symlinkEscapeSubpath).path, File(root, cacheName), root)
    }

    @Test
    fun developServiceFindsCheckpointsAcrossRollVideosAndCacheAndPrunesStaging() {
        val root = temporary.newFolder(appRootName)
        val rollVideos = File(root, videosPath).apply { mkdirs() }
        val cacheCaptures = File(root, "$cacheName/captures").apply { mkdirs() }
        val rollCkpt = File(rollVideos, "clip_dev_1.mov.ckpt.json").apply { writeText("{}") }
        val cacheCkpt = File(cacheCaptures, "clip_dev_2.mov.ckpt.json").apply { writeText("{}") }
        val found = FilmicVideoDevelopService.listCheckpointFiles(listOf(rollVideos, cacheCaptures))
        assertEquals(setOf(rollCkpt, cacheCkpt), found.toSet())

        val orphanPart = File(rollVideos, "clip_dev_stale.mov.part.mp4").apply {
            writeBytes(byteArrayOf(1, 2, 3, 4))
        }
        assertTrue(orphanPart.exists())
        FilmicVideoDevelopService.pruneOrphanedStagingArtifacts(rollVideos)
        assertTrue(!orphanPart.exists())
    }
}
