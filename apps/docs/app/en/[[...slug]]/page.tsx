import { english } from "../../../lib/source";
import { articles } from "../../article";

export function generateStaticParams() {
  return english.generateParams();
}

const { Page, generateMetadata } = articles(english, "Helmr Docs");
export { Page as default, generateMetadata };
