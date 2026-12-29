import { source } from "../../../lib/source";
import { articles } from "../../article";

export function generateStaticParams() {
  return source.generateParams();
}

const { Page, generateMetadata } = articles(source, "Helmr 使用文档");
export { Page as default, generateMetadata };
