package dev.androidcode.avatars

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.glance.GlanceId
import androidx.glance.GlanceModifier
import androidx.glance.Image
import androidx.glance.ImageProvider
import androidx.glance.appwidget.GlanceAppWidget
import androidx.glance.appwidget.GlanceAppWidgetReceiver
import androidx.glance.appwidget.cornerRadius
import androidx.glance.appwidget.provideContent
import androidx.glance.background
import androidx.glance.layout.Alignment
import androidx.glance.layout.Box
import androidx.glance.layout.Column
import androidx.glance.layout.Row
import androidx.glance.layout.Spacer
import androidx.glance.layout.fillMaxSize
import androidx.glance.layout.fillMaxWidth
import androidx.glance.layout.height
import androidx.glance.layout.padding
import androidx.glance.layout.size
import androidx.glance.layout.width
import androidx.glance.text.FontWeight
import androidx.glance.text.Text
import androidx.glance.text.TextStyle
import androidx.glance.unit.ColorProvider

/**
 * Snapshot item rendered inside Jetpack Glance home-screen widgets (Bible Section 4.4).
 * Widgets strictly use static WebP exports (never Rive) and refresh on bot state changes.
 */
data class WidgetBotItem(
    val botName: String,
    val skinId: String = "doi-hinh",
    val variantSlug: String,
    val state: BotState,
    val evolutionLevel: Int = 0,
    val number: Int? = null,
) {
    /**
     * Exact static WebP asset filename following Bible Section 6.6 naming convention:
     * `avatar_<set>_<variant>_<state>_<size>.webp`.
     */
    fun webpAssetName(sizePx: Int): String =
        "avatar_${skinId}_${variantSlug}_${state.slug}_${sizePx}.webp"
}

/**
 * Resolves static pre-exported WebP assets bundled in `assets/avatars/webp/` for Glance widgets.
 */
object WidgetWebpResolver {
    fun loadStaticBitmap(context: Context, item: WidgetBotItem, sizePx: Int = 96): Bitmap? =
        runCatching {
            val path = "avatars/webp/${item.webpAssetName(sizePx)}"
            context.assets.open(path).use { stream -> BitmapFactory.decodeStream(stream) }
        }.getOrNull()
}

/**
 * Small 2×2 Home-Screen Widget (Bible Section 4.4):
 * Shows 1 currently active bot + static WebP avatar + live state badge.
 */
class SmallBotAvatarWidget(
    private val loadActiveBot: suspend (Context) -> WidgetBotItem = {
        WidgetBotItem(
            botName = "Tiền Đạo #9",
            variantSlug = "tien-dao",
            state = BotState.IDLE,
            evolutionLevel = 0,
            number = 9,
        )
    },
) : GlanceAppWidget() {

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val bot = loadActiveBot(context)
        val bitmap = WidgetWebpResolver.loadStaticBitmap(context, bot, sizePx = 96)
        provideContent {
            SmallBotWidgetContent(bot = bot, bitmap = bitmap)
        }
    }
}

@Composable
internal fun SmallBotWidgetContent(bot: WidgetBotItem, bitmap: Bitmap?) {
    val stateColor = AvatarTokens.stateColor(bot.state, dark = true)
    Column(
        modifier = GlanceModifier
            .fillMaxSize()
            .background(Color(0xFF161B22))
            .cornerRadius(20.dp)
            .padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        if (bitmap != null) {
            Image(
                provider = ImageProvider(bitmap),
                contentDescription = "${bot.botName} — ${bot.state.displayNameVi}",
                modifier = GlanceModifier.size(72.dp),
            )
        } else {
            // Static fallback badge when WebP asset is not yet bundled in host app
            Box(
                modifier = GlanceModifier
                    .size(56.dp)
                    .background(stateColor.copy(alpha = 0.22f))
                    .cornerRadius(28.dp),
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = bot.number?.toString() ?: "XI",
                    style = TextStyle(
                        color = ColorProvider(Color(0xFFE6EDF3)),
                        fontSize = 20.sp,
                        fontWeight = FontWeight.Bold,
                    ),
                )
            }
        }
        Spacer(modifier = GlanceModifier.height(6.dp))
        Text(
            text = bot.botName,
            maxLines = 1,
            style = TextStyle(
                color = ColorProvider(Color(0xFFE6EDF3)),
                fontSize = 13.sp,
                fontWeight = FontWeight.Bold,
            ),
        )
        Text(
            text = bot.state.displayNameVi,
            maxLines = 1,
            style = TextStyle(
                color = ColorProvider(stateColor),
                fontSize = 11.sp,
                fontWeight = FontWeight.Medium,
            ),
        )
    }
}

/**
 * Medium 4×2 Home-Screen Widget (Bible Section 4.4):
 * Shows a squad formation of up to 4 bots with static WebP avatars, state, and evolution level.
 */
class MediumSquadAvatarWidget(
    private val loadSquad: suspend (Context) -> List<WidgetBotItem> = {
        listOf(
            WidgetBotItem("Thủ Môn", variantSlug = "thu-mon", state = BotState.IDLE, evolutionLevel = 1, number = 1),
            WidgetBotItem("Kiến Thiết", variantSlug = "tien-ve-kien-thiet", state = BotState.THINKING, evolutionLevel = 2, number = 8),
            WidgetBotItem("Tiền Đạo", variantSlug = "tien-dao", state = BotState.WORKING, evolutionLevel = 3, number = 9),
            WidgetBotItem("Trọng Tài", variantSlug = "trong-tai", state = BotState.SUCCESS, evolutionLevel = 2, number = null),
        )
    },
) : GlanceAppWidget() {

    override suspend fun provideGlance(context: Context, id: GlanceId) {
        val squad = loadSquad(context).take(4)
        val bitmaps = squad.map { WidgetWebpResolver.loadStaticBitmap(context, it, sizePx = 96) }
        provideContent {
            MediumSquadWidgetContent(squad = squad, bitmaps = bitmaps)
        }
    }
}

@Composable
internal fun MediumSquadWidgetContent(squad: List<WidgetBotItem>, bitmaps: List<Bitmap?>) {
    Column(
        modifier = GlanceModifier
            .fillMaxSize()
            .background(Color(0xFF161B22))
            .cornerRadius(20.dp)
            .padding(12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(
            text = "Đội Hình AndroidCode",
            style = TextStyle(
                color = ColorProvider(Color(0xFFE6EDF3)),
                fontSize = 13.sp,
                fontWeight = FontWeight.Bold,
            ),
        )
        Spacer(modifier = GlanceModifier.height(8.dp))
        Row(
            modifier = GlanceModifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            squad.take(4).forEachIndexed { idx, bot ->
                val stateColor = AvatarTokens.stateColor(bot.state, dark = true)
                Column(
                    modifier = GlanceModifier.defaultWeight().padding(horizontal = 4.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    val bmp = bitmaps.getOrNull(idx)
                    if (bmp != null) {
                        Image(
                            provider = ImageProvider(bmp),
                            contentDescription = "${bot.botName} — ${bot.state.displayNameVi}",
                            modifier = GlanceModifier.size(48.dp),
                        )
                    } else {
                        Box(
                            modifier = GlanceModifier
                                .size(44.dp)
                                .background(stateColor.copy(alpha = 0.24f))
                                .cornerRadius(22.dp),
                            contentAlignment = Alignment.Center,
                        ) {
                            Text(
                                text = bot.number?.toString() ?: "★",
                                style = TextStyle(
                                    color = ColorProvider(Color(0xFFE6EDF3)),
                                    fontSize = 15.sp,
                                    fontWeight = FontWeight.Bold,
                                ),
                            )
                        }
                    }
                    Spacer(modifier = GlanceModifier.height(4.dp))
                    Text(
                        text = bot.botName,
                        maxLines = 1,
                        style = TextStyle(
                            color = ColorProvider(Color(0xFFE6EDF3)),
                            fontSize = 11.sp,
                            fontWeight = FontWeight.Medium,
                        ),
                    )
                    Text(
                        text = "Lv.${bot.evolutionLevel} · ${bot.state.displayNameVi}",
                        maxLines = 1,
                        style = TextStyle(
                            color = ColorProvider(stateColor),
                            fontSize = 10.sp,
                        ),
                    )
                }
                if (idx < squad.lastIndex) {
                    Spacer(modifier = GlanceModifier.width(2.dp))
                }
            }
        }
    }
}

class SmallBotAvatarWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = SmallBotAvatarWidget()
}

class MediumSquadAvatarWidgetReceiver : GlanceAppWidgetReceiver() {
    override val glanceAppWidget: GlanceAppWidget = MediumSquadAvatarWidget()
}
