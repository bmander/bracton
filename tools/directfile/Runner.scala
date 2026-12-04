// Runs Direct File's fact dictionary over each scenario and writes every derived fact that comes
// out complete, one JSON object per scenario: { "scenario": name, "facts": { path: value } }.
// The XML is read the way backend/.../XmlProcessor.java and FactGraphLoader.java read it.
// Usage: Runner <tax-dir> <out-dir> <scenario.json or a directory of them>...

import gov.irs.factgraph.*
import gov.irs.factgraph.definitions.*
import gov.irs.factgraph.definitions.fact.*
import gov.irs.factgraph.persisters.InMemoryPersister
import gov.irs.factgraph.monads.MaybeVector
import org.w3c.dom.{Element, Node}
import javax.xml.parsers.DocumentBuilderFactory
import java.io.File
import java.nio.file.{Files, Paths}

object Runner:
  case class Opt(name: String, value: String) extends OptionConfigTrait
  case class Lim(operation: String, level: LimitLevel, node: CompNodeConfigTrait) extends LimitConfigTrait
  case class MetaC(version: String) extends gov.irs.factgraph.definitions.meta.MetaConfigTrait

  def elems(n: Node): Seq[Element] =
    val ns = n.getChildNodes
    (0 until ns.getLength).map(ns.item).collect { case e: Element => e }

  def child(e: Element, name: String): Option[Element] = elems(e).find(_.getNodeName == name)

  def attrs(n: Node): Seq[Opt] =
    val as = n.getAttributes
    if as == null then Seq.empty
    else (0 until as.getLength).map(as.item).map(a => Opt(a.getNodeName, a.getNodeValue.strip)).toList

  def comp(n: Node): CompNodeConfigTrait =
    val ns = n.getChildNodes
    var text = ""
    val kids = (0 until ns.getLength).map(ns.item).flatMap { c =>
      c.getNodeType match
        case Node.ELEMENT_NODE => Some(comp(c))
        case Node.TEXT_NODE | Node.CDATA_SECTION_NODE => text = c.getNodeValue; None
        case _ => None
    }
    val t = text.strip
    CompNodeConfigElement(n.getNodeName, kids.toList, attrs(n).toList ++ (if t.nonEmpty then Seq(Opt("value", t)) else Seq.empty))

  def single(e: Element, name: String): Option[CompNodeConfigTrait] =
    child(e, name).flatMap(c => elems(c).headOption).map(comp)

  def writable(e: Element): Option[WritableConfigTrait] =
    child(e, "Writable").flatMap { w =>
      val ks = elems(w)
      ks.find(_.getNodeName != "Limit").map { k =>
        val opts = attrs(k)
        val alias = opts.find(_.name == "collection").map(_.value)
        val limits = ks.filter(_.getNodeName == "Limit").map { l =>
          val la = attrs(l).map(o => o.name -> o.value).toMap
          val level = if la.getOrElse("level", "Error").equalsIgnoreCase("warn") then LimitLevel.Warn else LimitLevel.Error
          Lim(la("type"), level, comp(elems(l).head))
        }
        WritableConfigElement(k.getNodeName, opts.filter(_.name != "collection"), limits, alias)
      }
    }

  def main(args: Array[String]): Unit =
    val dbf = DocumentBuilderFactory.newInstance()
    dbf.setFeature("http://apache.org/xml/features/disallow-doctype-decl", true)
    val files = File(args(0)).listFiles.filter(_.getName.endsWith(".xml")).sortBy(_.getName)
    val facts = files.toSeq.flatMap { f =>
      val doc = dbf.newDocumentBuilder().parse(f)
      val root = doc.getDocumentElement
      child(root, "Facts").toSeq.flatMap(elems).filter(_.getNodeName == "Fact").map { e =>
        FactConfigElement(e.getAttribute("path"), writable(e), single(e, "Derived"), single(e, "Placeholder"))
      }
    }
    val derived = facts.filter(_.writable.isEmpty).map(_.path)
    val dictionary = FactDictionary.fromConfig(FactDictionaryConfigElement(MetaC("scenario-runner"), facts))
    System.err.println(s"${facts.size} facts, ${derived.size} derived")

    val out = Paths.get(args(1))
    Files.createDirectories(out)
    val scenarios = args.drop(2).flatMap { a =>
      val f = File(a)
      if f.isDirectory then f.listFiles.filter(_.getName.endsWith(".json")).sortBy(_.getName).map(_.getPath) else Array(a)
    }
    for scenario <- scenarios do
      val name = File(scenario).getName.stripSuffix(".json")
      val json = ujson.read(Files.readString(Paths.get(scenario)))
      val graph = Graph(dictionary, InMemoryPersister(ujson.write(json("facts"))))
      val values = ujson.Obj()
      def put(path: String): Unit =
        try
          graph.get(path) match
            case r if r.complete => values(path) = r.get.toString
            case _ => ()
        catch case _: Throwable => ()
      for p <- derived do
        val star = p.indexOf("/*")
        if star < 0 then put(p)
        else if p.indexOf("/*", star + 2) < 0 then
          val coll = p.substring(0, star)
          val items =
            try graph.getCollectionPaths(coll + "/*")
            catch case _: Throwable => Seq.empty
          for item <- items do put(item + p.substring(star + 2))
      Files.writeString(out.resolve(name + ".json"), ujson.write(ujson.Obj("scenario" -> name, "facts" -> values), indent = 1))
      System.err.println(s"$name: ${values.value.size}")
