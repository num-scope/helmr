import { ImageZoom } from "fumadocs-ui/components/image-zoom";
import spaces from "../../landing/public/assets/spaces.webp";
import agents from "../../landing/public/assets/agents.webp";
import bots from "../../landing/public/assets/bots.webp";
import spacesEn from "../../landing/public/assets/spaces-en.webp";
import agentsEn from "../../landing/public/assets/agents-en.webp";
import botsEn from "../../landing/public/assets/bots-en.webp";

const screenshots = { spaces, agents, bots, spacesEn, agentsEn, botsEn };

export function Screenshot({ name, alt }: { name: keyof typeof screenshots; alt: string }) {
  const { src, width, height } = screenshots[name];
  return (
    <figure>
      <ImageZoom src={src} width={width} height={height} alt={alt} caption={alt} />
      <figcaption>{alt}</figcaption>
    </figure>
  );
}
